{
  lib,
  rustPlatform,
  openssl,
  pkg-config,
}:

rustPlatform.buildRustPackage (finalAttrs: {
  pname = "vtubfetch";
  version = "0.2.4";

  src = ./.;
  
  cargoLock.lockFile = ./Cargo.lock;

  nativeBuildInputs = [pkg-config];

  buildInputs = [openssl];
  
  meta = with lib; {
    description = "Rust vtubers fetcher";
    homepage = "https://codeberg.org/Willowispll/${finalAttrs.pname}";
    license = licenses.mit;
    maintainers = with maintainers; [ willowispll ];
    platforms = platforms.unix;
    mainProgram = "vtubfetch";
  };
})
