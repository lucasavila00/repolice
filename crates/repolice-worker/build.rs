//! Gets the programs of the shell, which the library has inside: a release of wasi-programs. `WASI_PROGRAMS` can name the archive on
//! this computer, for a build with no network.

use std::error::Error;
use std::path::Path;
use std::{env, fs};

use sha2::{Digest as _, Sha256};

const URL: &str = "https://github.com/lucasavila00/wasi-programs/releases/download/v0.1.0/wasi-programs-0.1.0.tar.gz";
const SHA256: &str = "ac179a4c14a711cda78ba697055f9209c6ffb66ebb65774f27166f52ab7f5e77";

fn main() -> Result<(), Box<dyn Error>> {
    println!("cargo::rerun-if-changed=build.rs");
    println!("cargo::rerun-if-env-changed=WASI_PROGRAMS");
    let archive = match env::var_os("WASI_PROGRAMS") {
        Some(path) => fs::read(path)?,
        None => ureq::get(URL).call()?.body_mut().with_config().limit(64 << 20).read_to_vec()?,
    };
    let sum: String = Sha256::digest(&archive).iter().map(|byte| format!("{byte:02x}")).collect();
    if sum != SHA256 {
        return Err(
            format!("the SHA-256 of the programs of the shell is {sum}, and not {SHA256}").into()
        );
    }
    fs::write(Path::new(&env::var("OUT_DIR")?).join("programs.tar.gz"), archive)?;
    Ok(())
}
