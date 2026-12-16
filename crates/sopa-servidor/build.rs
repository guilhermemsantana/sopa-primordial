//! Compila o frontend (`web/`) para que `cargo run --release` suba tudo com um
//! único comando. O resultado (`web/dist`) é embutido no binário com rust-embed.
//!
//! Defina `SOPA_PULAR_WEB=1` para pular este passo (modo de desenvolvimento,
//! com o Vite servindo o frontend com hot reload).

use std::path::Path;
use std::process::Command;

fn main() {
    let raiz = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../web");
    let dist = raiz.join("dist");
    println!("cargo:rerun-if-env-changed=SOPA_PULAR_WEB");
    for item in [
        "src",
        "index.html",
        "package.json",
        "package-lock.json",
        "vite.config.ts",
        "tsconfig.json",
    ] {
        println!("cargo:rerun-if-changed={}", raiz.join(item).display());
    }

    if std::env::var_os("SOPA_PULAR_WEB").is_some() {
        // rust-embed exige que a pasta exista em tempo de compilação.
        std::fs::create_dir_all(&dist).ok();
        return;
    }

    let npm = if cfg!(windows) { "npm.cmd" } else { "npm" };
    if Command::new(npm).arg("--version").output().is_err() {
        panic!(
            "\n\nNode.js/npm não encontrado. O frontend precisa dele para compilar.\n\
             Instale com `brew install node` (veja o README) ou rode com SOPA_PULAR_WEB=1.\n\n"
        );
    }
    let rodar = |args: &[&str]| {
        let status = Command::new(npm)
            .args(args)
            .current_dir(&raiz)
            .status()
            .unwrap_or_else(|e| panic!("falha ao executar npm {args:?}: {e}"));
        if !status.success() {
            panic!("npm {args:?} falhou (veja a saída acima)");
        }
    };
    if !raiz.join("node_modules").exists() {
        rodar(&["ci", "--no-audit", "--no-fund"]);
    }
    rodar(&["run", "build"]);
}
