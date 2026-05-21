use bytes::Bytes;
use rascii_art::{RenderOptions, render_image_to};
use select::node::{Children, Node};
use select::{
    document::Document,
    predicate,
    predicate::{Attr, Name},
};
use serde::{Deserialize, Serialize};
use std::borrow::Cow;
use std::collections::VecDeque;
use std::env::home_dir;
use std::fmt::Write;
use std::fs;
use std::path::{Path, PathBuf};
use std::string::{String, ToString};
use yansi::Paint;

#[derive(Deserialize, Serialize)]
struct Vtuber {
    name: Option<String>,
    image_url: Option<String>,
    image_quote: Option<String>,
    details: VtuberDetails,
}

#[derive(Deserialize, Serialize)]
struct VtuberDetails {
    original_name: Option<String>,
    debut_date: Option<String>,
    retirement_date: Option<String>,
    nicknames: Option<String>,
    affiliation: Option<String>,
    channel: Option<String>,
    gender: Option<String>,
    age: Option<String>,
    birthday: Option<String>,
    height: Option<String>,
    fan_name: Option<String>,
    emoji: Option<String>,
}

#[derive(Deserialize)]
struct ApiResponse {
    parse: ParseContent,
}

#[derive(Deserialize)]
struct ParseContent {
    text: TextContent,
}

#[derive(Deserialize)]
struct TextContent {
    #[serde(rename = "*")]
    html: String,
}

#[derive(Deserialize)]
struct SearchResponse {
    query: SearchQuery,
}

#[derive(Deserialize)]
struct SearchQuery {
    search: Vec<SearchResult>,
}

#[derive(Deserialize)]
struct SearchResult {
    title: String,
}

fn main() {
    let home_dir = home_dir().expect("home dir");
    let cache_dir: PathBuf = [&home_dir, Path::new(".cache/vtubfetch/")]
        .into_iter()
        .collect();

    let query = std::env::args().skip(1).collect::<Vec<_>>().join(" ");
    if query.is_empty() {
        eprintln!("Usage: vtubfetch <VTuber name>");
        std::process::exit(1);
    }

    let page_name = query.replace(" ", "_");

    let vtuber = match fetch_vtuber(&page_name) {
        Some(v) => v,
        None => {
            let results = search_vtuber(&query);
            let mut found = None;
            for title in &results {
                if let Some(v) = fetch_vtuber(&title.replace(" ", "_")) {
                    found = Some(v);
                    break;
                }
            }
            match found {
                Some(v) => v,
                None => {
                    if results.is_empty() {
                        eprintln!("No VTuber found matching '{}'", query);
                    } else {
                        eprintln!("Could not fetch any results for '{}'", query);
                    }
                    std::process::exit(1);
                }
            }
        }
    };

    let vt_path: PathBuf = [&cache_dir, Path::new(&vtuber.name.clone().unwrap())]
        .into_iter()
        .collect();
    fs::create_dir_all(&vt_path).unwrap();
    fs::write(
        vt_path.join("meta.json"),
        serde_json::to_string(&vtuber).unwrap(),
    )
    .expect("failed to write meta");

    let Vtuber {
        name,
        image_url,
        image_quote,
        details,
    } = vtuber;

    let image_bytes = download_image(
        image_url.unwrap_or_else(|| "https://image.pngaaa.com/13/1887013-middle.png".to_string()),
    );
    fs::write(vt_path.join("image.png"), &image_bytes).expect("failed to write image");

    print_details(image_to_ascii(&image_bytes), details, name, image_quote);
}

macro_rules! get_var_div {
    ($var: ident, $filter_mapper: expr $(, $post_processing:expr)*) => {
      let $var = $var.and_then(|var| {
            Document::from(&var as &str)
                .find(Name("div"))
                .filter_map($filter_mapper)
                .next()
                $( .map($post_processing) )*
        });
    };
}

macro_rules! get_var_img {
    ($var: ident, $filter_mapper: expr $(, $post_processing:expr)*) => {
      let $var = $var.and_then(|var| {
            Document::from(&var as &str)
                .find(Name("img"))
                .filter_map($filter_mapper)
                .next()
                $( .map($post_processing) )*
        });
    };
}

macro_rules! get_vars_a {
    ($var: ident, $filter_mapper: expr $(, $post_processing:expr)*) => {
      let $var = match $var {
        Some(var) => {
          Some(Document::from(&var as &str)
            .find(Name("a"))
            .filter_map($filter_mapper)
            $( .map($post_processing) )*
            .collect::<Vec<_>>())
        },
        None => None
      };
    };
}

macro_rules! get_var_figcaption {
    ($var: ident, $filter_mapper: expr $(, $post_processing:expr)*) => {
      let $var = $var.and_then(|var| {
            Document::from(&var as &str)
                .find(Name("figcaption"))
                .filter_map($filter_mapper)
                .next()
                $( .map($post_processing) )*
        });
    };
}

fn info_gathering(bind: Document) -> Vtuber {
    fn strip_sup(node: Node) -> String {
        let mut string = String::new();
        recur(&node, &mut string);
        return string;

        fn recur(node: &Node, string: &mut String) {
            if node.is(predicate::Text) {
                string.push_str(node.as_text().unwrap());
                return;
            }
            for child in node.children() {
                if child.name() == Some("sup") {
                    continue;
                }
                recur(&child, string)
            }
        }
    }
    fn lines_to_comma(text: String) -> String {
        text.replace("<br>", ", ")
    }
    fn children_to_comma(children: Children) -> String {
        let mut output = String::new();
        let mut vec = VecDeque::new();
        let mut count = 0;

        vec.push_back((true, true, children));

        while let Some((mut first, comma, mut children)) = vec.pop_front() {
            while let Some(child) = children.next() {
                if let Some(text) = child.as_text() {
                    if first {
                        first = false;
                    } else if comma {
                        output.push_str(", ");
                    }
                    output.push_str(text);
                    count += 1;
                    if count >= 4 {
                        return output;
                    }
                } else if child.name() != Some("sup") && child.first_child().is_some() {
                    vec.push_front((true, comma, children));
                    vec.push_front((first, false, child.children()));
                    break;
                }
            }
        }

        output
    }

    let name = bind
        .find(Attr("data-source", "title1"))
        .map(|n| n.inner_html())
        .next();

    let original_name: Option<String> = bind
        .find(Attr("data-source", "original_name"))
        .map(|n| n.inner_html())
        .next();
    get_var_div!(original_name, |n| Some(n.text()), lines_to_comma);

    let debut_date = bind
        .find(Attr("data-source", "debut_date"))
        .map(|n| n.inner_html())
        .next();
    get_var_div!(debut_date, Some, strip_sup);

    let retirement_date = bind
        .find(Attr("data-source", "retirement_date"))
        .map(|n| n.inner_html())
        .next();
    get_var_div!(retirement_date, Some, strip_sup);

    let nicknames = bind
        .find(Attr("data-source", "nick_name"))
        .map(|n| n.inner_html())
        .next();
    get_var_div!(nicknames, |n| Some(n.children()), children_to_comma);

    let affiliation = bind
        .find(Attr("data-source", "affiliation"))
        .map(|n| n.inner_html())
        .next();
    get_var_div!(affiliation, |n| Some(n.text()), |title| title.to_string());

    let channels = bind
        .find(Attr("data-source", "channel"))
        .map(|n| n.inner_html())
        .next();
    get_vars_a!(channels, |n| n.attr("href"), |url| url.to_string());
    let channel = channels.map(|channels| channels.join("\n"));

    let gender = bind
        .find(Attr("data-source", "gender"))
        .map(|n| n.inner_html())
        .next();
    get_var_div!(gender, |n| Some(n.inner_html()));

    let age = bind
        .find(Attr("data-source", "age"))
        .map(|n| n.inner_html())
        .next();
    get_var_div!(age, Some, strip_sup);

    let birthday = bind
        .find(Attr("data-source", "birthday"))
        .map(|n| n.inner_html())
        .next();
    get_var_div!(birthday, Some, strip_sup);

    let height = bind
        .find(Attr("data-source", "height"))
        .map(|n| n.inner_html())
        .next();
    get_var_div!(height, Some, strip_sup);

    let fan_name = bind
        .find(Attr("data-source", "fan_name"))
        .map(|n| n.inner_html())
        .next();
    get_var_div!(fan_name, |n| Some(n.children()), children_to_comma);

    let emoji = bind
        .find(Attr("data-source", "emoji"))
        .map(|n| n.inner_html())
        .next();
    get_var_div!(emoji, |n| Some(n.inner_html()));

    let image_url = bind
        .find(Attr("data-source", "image1"))
        .map(|n| n.inner_html())
        .next();
    get_var_img!(image_url, |n| n.attr("src"), |src| src.to_string());

    let image_quote = bind
        .find(Attr("data-source", "image1"))
        .map(|n| n.inner_html())
        .next();
    get_var_figcaption!(image_quote, |n| Some(n.text()));

    Vtuber {
        name,
        image_url,
        image_quote,
        details: VtuberDetails {
            original_name,
            debut_date,
            retirement_date,
            nicknames,
            affiliation,
            channel,
            gender,
            age,
            birthday,
            height,
            fan_name,
            emoji,
        },
    }
}

fn download_image(image_url: String) -> Bytes {
    reqwest::blocking::get(image_url)
        .expect("PATH ERROR")
        .bytes()
        .expect("Unable to get image")
}

fn fetch_vtuber(page_name: &str) -> Option<Vtuber> {
    let url = format!(
        "https://virtualyoutuber.fandom.com/api.php?action=parse&page={}&prop=text&format=json",
        page_name
    );
    let api_response: ApiResponse = reqwest::blocking::get(&url).ok()?.json().ok()?;
    let doc = Document::from(api_response.parse.text.html.as_str());
    let vtuber = info_gathering(doc);
    vtuber.name.is_some().then_some(vtuber)
}

fn search_vtuber(query: &str) -> Vec<String> {
    let url = format!(
        "https://virtualyoutuber.fandom.com/api.php?action=query&list=search&srsearch={}&format=json",
        query
    );
    let resp: SearchResponse = match reqwest::blocking::get(&url) {
        Ok(r) => match r.json() {
            Ok(j) => j,
            Err(_) => return Vec::new(),
        },
        Err(_) => return Vec::new(),
    };
    resp.query.search.into_iter().map(|r| r.title).collect()
}

fn image_to_ascii(image_bytes: &[u8]) -> String {
    let image = image::load_from_memory(image_bytes).expect("Unable to decode image");

    let width: f64 = 50.0;
    let height: f64 = width / 2.5;
    let mut buffer: String = String::new();
    render_image_to(
        &image,
        &mut buffer,
        &RenderOptions::new()
            .width(width as u32)
            .height(height as u32)
            .colored(true)
            .charset(rascii_art::charsets::DEFAULT),
    )
    .unwrap();

    buffer
}

fn print_details(
    image_buffer: String,
    details: VtuberDetails,
    name: Option<String>,
    image_quote: Option<String>,
) {
    let image_lines = image_buffer.lines();
    let contents: Vec<(&str, Option<Cow<str>>)> = vec![
        ("Name", name.map(Into::into)),
        ("Original Name", details.original_name.map(Into::into)),
        (
            "Debut Date",
            details
                .debut_date
                .map(|x| x.replace("YouTube: ", ""))
                .map(Into::into),
        ),
        ("Retirement Date", details.retirement_date.map(Into::into)),
        ("Quote", image_quote.map(Into::into)),
        ("Nicknames", details.nicknames.map(Into::into)),
        ("Affiliation", details.affiliation.map(Into::into)),
        ("Channel", details.channel.map(Into::into)),
        ("Gender", details.gender.map(Into::into)),
        ("Age", details.age.map(Into::into)),
        ("Birthday", details.birthday.map(Into::into)),
        ("Height", details.height.map(Into::into)),
        ("Fan Name", details.fan_name.map(Into::into)),
        ("Emoji", details.emoji.map(Into::into)),
    ];
    let mut content = String::new();
    for maybe_line in std::iter::repeat_n(None, 4).chain(contents.into_iter().map(Some)) {
        if let Some((title, value)) = maybe_line {
            if let Some(value) = value.as_deref() {
                write!(content, "{}: ", title.bold().blue(),).unwrap();
                let mut first = true;
                for line in value.lines() {
                    if !first {
                        content
                            .extend(std::iter::repeat_n(" ", title.chars().count() + ": ".len()));
                    } else {
                        first = false;
                    }
                    writeln!(content, "{line}").unwrap();
                }
            }
        } else {
            writeln!(content).unwrap();
        }
    }

    for (img_line, content_line) in image_lines.zip(content.lines().chain(std::iter::repeat(""))) {
        println!("{img_line}   {content_line}");
    }
}
