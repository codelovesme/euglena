use std::fs;
use std::path::Path;

use crate::invocation::command_prefix;

/// Scaffold a new Euglena project in a directory named `name`.
///
/// `web` scaffolds one that runs in a browser instead of on a machine. The
/// difference is small on purpose: a manifest that says so, a page to load
/// the module into, and a gene that draws instead of one that answers. What
/// it deliberately does *not* write is the page's half of the browser
/// modules — `code build --target wasm` emits that beside the module it
/// built, because it is output rather than source. Scaffolding it would be
/// handing the application a copy to keep in step with a runtime it does not
/// control, and a copy that falls behind fails in the browser, at a distance
/// from the change that broke it.
///
/// `service` scaffolds one that listens on its own port instead of being held
/// by a host: `net_server` configured from `PORT` and `HOST`, read when it
/// starts, and a Dockerfile that puts the binary `build --release` writes into
/// a slim image. The build links its modules in, so the binary is the whole
/// application; the image adds certificates, a user that is not root, and
/// nothing secret.
pub fn run(name: &str, web: bool, service: bool) {
    let project = Path::new(name);

    if project.exists() {
        eprintln!("euglena: directory '{}' already exists", name);
        std::process::exit(1);
    }

    // Create directory layout
    fs::create_dir_all(project.join("src")).expect("failed to create src/");
    fs::create_dir_all(project.join("tests")).expect("failed to create tests/");
    // `.code/` marks the project root — what `link` walks up to find
    // installed modules, and where `code install` puts them. Without it,
    // an `add` run inside a scaffolded app would resolve against whatever
    // ancestor directory happens to have a `.code/` of its own.
    fs::create_dir_all(project.join(".code")).expect("failed to create .code/");

    // Write manifest.json — the single source of truth for cell name + organelles.
    fs::write(
        project.join("manifest.json"),
        manifest_template(name, web, service),
    )
    .expect("failed to write manifest.json");

    // Write a starter nucleus gene.
    fs::write(
        project.join("src/nucleus.gene.code"),
        if web {
            web_gene_template()
        } else if service {
            service_gene_template()
        } else {
            nucleus_gene_template()
        },
    )
    .expect("failed to write src/nucleus.gene.code");

    if web {
        // The page: the application's own, and the only part of a browser
        // build it is expected to edit — its title, where the module draws,
        // anything else it wants to load.
        fs::create_dir_all(project.join("web")).expect("failed to create web/");
        fs::write(project.join("web/index.html"), index_html_template(name))
            .expect("failed to write web/index.html");
    }

    if service {
        // Its own file, so it links after the handlers it serves: genes link
        // alphabetically, and `Listen` runs at link time.
        fs::write(project.join("src/server.gene.code"), server_gene_template())
            .expect("failed to write src/server.gene.code");
        // Local values only. The image sets its own, and a deployment passes
        // the rest as environment.
        fs::write(project.join(".env"), "HOST=127.0.0.1\nPORT=8090\n")
            .expect("failed to write .env");
        fs::write(project.join("Dockerfile"), dockerfile_template(name))
            .expect("failed to write Dockerfile");
        fs::write(project.join(".dockerignore"), dockerignore_template(name))
            .expect("failed to write .dockerignore");
    }

    // Empty lockfile — marks the project root for `code install`/`link`.
    fs::write(project.join(".code/lock.json"), "{\n  \"modules\": {}\n}\n")
        .expect("failed to write .code/lock.json");

    // A starter test fixture so `euglena test` has something to say. A
    // browser app's has a page of its own: the fixture's stand-in for `dom`.
    let fixture = if web {
        fs::write(project.join("tests/page.code"), page_template())
            .expect("failed to write tests/page.code");
        web_fixture_template()
    } else if service {
        service_fixture_template()
    } else {
        test_fixture_template()
    };
    fs::write(project.join("tests/nucleus.code"), fixture)
        .expect("failed to write tests/nucleus.code");

    fs::write(project.join(".gitignore"), gitignore_template(web, service))
        .expect("failed to write .gitignore");

    println!("Created Euglena app '{}'", name);
    println!();
    println!(
        "  {}/manifest.json          <- cell name and organelles",
        name
    );
    println!(
        "  {}/src/nucleus.gene.code  <- boot gene (auto-detected)",
        name
    );
    println!();
    let cmd = command_prefix();
    println!("Next steps:");
    println!("  cd {}", name);
    if web {
        println!("  {cmd} install                        (the organelles, for the browser)");
        println!("  {cmd} build --target wasm -o web/{name}.wasm");
        println!("  python3 -m http.server --directory web");
        println!();
        println!("`code build` writes web/host.mjs beside the module — the page's half of");
        println!("the browser organelles. It is output: ignored, and rewritten every build.");
    } else if service {
        println!("  {cmd} install                        (net_server, env and console)");
        println!("  {cmd} run                            (listens on 127.0.0.1:8090, from .env)");
        println!("  {cmd} build --release");
        println!("  docker build -t {name} .");
        println!("  docker run -p 8080:8080 {name}");
        println!();
        println!("Ask it: curl -d '{{\"_class\":\"Ping\",\"value\":1}}' localhost:8080/{name}");
    } else {
        println!("  {cmd} run   (needs a `code` interpreter on PATH — e.g. `cdlvsm install code`)");
    }
    println!();
    println!("Add more genes as src/*.gene.code. Each links what it uses: an organelle by its");
    println!("module's name, another gene by its file's.");
    println!("Add an organelle: {cmd} install <name>   (fetches it via `code install` and");
    println!("declares it in manifest.json).");
}

// ---------------------------------------------------------------------------
// Templates
// ---------------------------------------------------------------------------

fn manifest_template(name: &str, web: bool, service: bool) -> String {
    // `runtime` is what tells `euglena install` which bytes to fetch: a page
    // cannot open a `.so`, so a browser app gets the archive that links in.
    // A manifest that says nothing means a machine, which is what every app
    // said before there was a second answer.
    //
    // A service's `${PORT}` and `${HOST}` are read when it starts, through
    // `env`, so one build runs anywhere it is told where to listen.
    let (runtime, organelles) = if web {
        ("web", "\n    \"dom\": \"dom\"\n  ")
    } else if service {
        (
            "native",
            r#"
    "con": "console",
    "env": "env",
    "net": {
      "module": "net_server",
      "config": {
        "host": "${HOST}",
        "port": "${PORT}"
      }
    }
  "#,
        )
    } else {
        ("native", "")
    };
    format!(
        r#"{{
  "name": "{name}",
  "title": "{name}",
  "description": "A new Euglena application.",
  "runtime": "{runtime}",
  "organelles": {{{organelles}}}
}}
"#
    )
}

/// Every construct here needs nothing installed — `code run` works with a
/// bare `code install`-free project, and the nucleus gene should too.
fn nucleus_gene_template() -> &'static str {
    r#"| Nucleus gene — the cell's boot handler.
|
| Any src/*.gene.code file is part of the app. Another gene that sends to this
| one links it: `link "nucleus.gene.code" as nucleus_gene`. So does a gene
| that uses an organelle: `link "console" as con`.

gene_name = "nucleus"

EuglenaHasBeenBorn { cell_name ∈ String } =>
    return Alive { cell_name = cell_name }
"#
}

/// A service answers whatever particles its handlers name; net_server hands
/// each one in as it was sent, so a handler is the whole of an endpoint.
fn service_gene_template() -> &'static str {
    r#"| Nucleus gene — what the service answers.
|
| Any src/*.gene.code file is part of the app. A particle POSTed to the
| service arrives here with its `_class` intact, and the handler's answer is
| the reply, so each handler is one endpoint.
| `…` lets through what the server adds, such as the `app` in the address.

gene_name = "nucleus"

EuglenaHasBeenBorn { cell_name ∈ String } =>
    return Alive { cell_name = cell_name }

Ping { value ∈ Any, … } =>
    return Pong { value = value }
"#
}

/// Starting to listen is its own gene so that it links last.
fn server_gene_template() -> &'static str {
    r#"| Server — start listening.
|
| `net` was configured from HOST and PORT before any gene linked, and genes
| link alphabetically, so the handlers this serves are already registered.
| The service lives as long as the listener does; nothing keeps it alive.

link "console" as con
link "net_server" as net

send Listen to net get listen
assert listen.ok

port = listen.port
send Print { value = "listening on port $port" } to con
"#
}

/// The image: the binary, and only what it needs beside it.
fn dockerfile_template(name: &str) -> String {
    format!(
        r#"# The image for {name}: the binary `euglena build --release` wrote, on a
# slim base.
#
#   euglena build --release
#   docker build -t {name} .
#   docker run -p 8080:8080 -e NAME=value {name}
#
# Nothing is built here. The binary links its modules in, so it is the whole
# application, and it reads PORT, HOST and every other ${{VAR}} when it starts:
# nothing secret is in it or in this image. The base needs a glibc at least as
# new as the one on the machine that built the binary.
#
# An application that needs more beside it (a tool, templates) adds a COPY
# below the binary's.
FROM debian:trixie-slim

# Certificates, so TLS to a database or an API can verify who answered.
RUN apt-get update  && apt-get install -y --no-install-recommends ca-certificates  && rm -rf /var/lib/apt/lists/*  && useradd --system --uid 10001 --no-create-home --shell /usr/sbin/nologin app

COPY --chmod=0555 build/{name} /app/{name}

USER 10001
ENV HOST=0.0.0.0 PORT=8080
EXPOSE 8080
ENTRYPOINT ["/app/{name}"]
"#
    )
}

/// Only the binary goes to the build: not `.env`, not the source.
fn dockerignore_template(name: &str) -> String {
    format!("*\n!build/{name}\n")
}

/// A gene that draws instead of one that answers.
///
/// It draws on being born and redraws on being clicked, which is the whole
/// shape of a browser application here: state at the top of the file, one
/// handler that builds the page from it, and events that change the state
/// and ask for the page again.
fn web_gene_template() -> &'static str {
    r##"| Nucleus gene — the cell's boot handler, and the page.
|
| Any src/*.gene.code file is part of the app. Another gene that sends to this
| one links it: `link "nucleus.gene.code" as nucleus_gene`. The handlers see
| this file's top level, which is where an application's own state belongs.

link "dom" as dom

clicks = 0

EuglenaHasBeenBorn { cell_name ∈ String } =>
    send Draw { title = cell_name } to this
    return Alive { cell_name = cell_name }

| A click is a particle: the tree says what it means, the page sends it back,
| and this handler answers it like any other.
Clicked { … } =>
    clicks = clicks + 1
    send Draw { title = "clicked" } to this
    return Counted { clicks = clicks }

| Everything the reader sees, rebuilt from `clicks`. Nothing is reached for
| and nothing is patched, so what is shown cannot drift from what is held.
Draw { title ∈ String } =>
    send Render {
        into = "#app"
        styles = {
            ".card" = { font = "16px system-ui, sans-serif", padding = "2rem" }
        }
        tree = {
            tag = "div"
            attrs = { class = "card" }
            children = [
                { tag = "h1", children = [title] }
                { tag = "p", children = ["clicked $clicks times"] }
                { tag = "button", on = { click = "Clicked" }, children = ["click me"] }
            ]
        }
    } to dom get r
    return Drawn { ok = r.ok }
"##
}

/// The page. Four lines, because everything else it would have done is in
/// the module or in the half `code build` writes beside it.
fn index_html_template(name: &str) -> String {
    format!(
        r#"<!doctype html>
<meta charset="utf-8">
<title>{name}</title>
<div id="app"></div>
<script type="module">
import {{ runWasm }} from './host.mjs';
await runWasm('{name}.wasm');
</script>
"#
    )
}

fn test_fixture_template() -> &'static str {
    r#"| A starter fixture for `euglena test`. Fixtures run in place, from
| tests/, so a gene under src/ is linked with a relative path.

link "../src/nucleus.gene.code" as nucleus_gene

send EuglenaHasBeenBorn { cell_name = "test" } to nucleus_gene get born
assert born ∈ Alive
assert born.cell_name = "test"
"#
}

/// The page a browser app's fixture draws on.
fn page_template() -> &'static str {
    r#"| The page of the fixtures: it keeps what was drawn last. A browser has the
| real one, the `dom` organelle; the fixture has the gene use this.

drawn = {}

Render { tree ∈ Object, … } =>
    drawn = tree
    return Rendered { ok = true }

Seen =>
    return Seen { tree = drawn }
"#
}

fn web_fixture_template() -> &'static str {
    r#"| A starter fixture for `euglena test`. Fixtures run in place, from
| tests/, so a gene under src/ is linked with a relative path. The gene draws
| on the page beside this file instead of a browser's.

link "page.code" as page
link "../src/nucleus.gene.code" as nucleus_gene
    use page for dom

send EuglenaHasBeenBorn { cell_name = "test" } to nucleus_gene
send Clicked to nucleus_gene get counted
assert counted.clicks = 1

send Seen to page get seen
assert (seen.tree.children ∈ Array) and seen.tree.children[1] = { tag = "p", children = ["clicked 1 times"] }
"#
}

fn service_fixture_template() -> &'static str {
    r#"| A starter fixture for `euglena test`. Fixtures run in place, from
| tests/, so a gene under src/ is linked with a relative path. It links the
| handlers and not the server, so nothing listens while it runs.

link "../src/nucleus.gene.code" as nucleus_gene

send Ping { value = 7 } to nucleus_gene get answer
assert answer ∈ Pong
assert answer.value = 7
"#
}

fn gitignore_template(web: bool, service: bool) -> String {
    let mut text = String::from(
        r#"# Installed organelle binaries, and installed genes. .code/lock.json
# (committed) pins what they are, so a checkout can reproduce both with
# `euglena install`.
.code/modules/
.code/genes/

# Generated from manifest.json + src/*.gene.code on every run/build/test.
main.code

# Where `euglena build` puts artifacts.
build/
"#,
    );
    if web {
        text.push_str(
            r#"
# The module, and the page's half of the browser organelles that `code build`
# writes beside it. Both are output: rebuilt from the genes and the manifest,
# and the half is only ever as new as the runtime it answers because the same
# build wrote them.
web/*.wasm
web/host.mjs
"#,
        );
    }
    if service {
        text.push_str(
            r#"
# Values for this machine. A deployment passes its own as environment.
.env
"#,
        );
    }
    text
}
