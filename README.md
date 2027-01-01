# euglena

The `euglena` CLI — scaffold, run, and build [Euglena](https://github.com/codelovesme)
applications. Euglena apps are written in the [Code](https://github.com/codelovesme/code)
language (**requires code >= 1.8.0**); this CLI is a thin cell layer on top
of the `code` toolchain: a `manifest.json` cell definition, `*.gene.code`
genes that auto-link, organelle `config` blocks, and mock mode. Everything else — the
project marker, the module installer and its lockfile, `format`, `test` — is
`code`'s own, and euglena wraps it rather than duplicating it.

> **Working on this repo (human or AI)?** Read [`AGENTS.md`](AGENTS.md) first —
> the layer boundary, the generated entry and its stamp, version floors, and the
> testing gotchas that have actually bitten.

## What is euglena's, and what is `code`'s

| | `code` | `euglena` |
|---|---|---|
| the language, the interpreter, the LLVM backend | ✔ | delegates |
| installing modules, `.code/lock.json` | ✔ | wraps as `install`/`uninstall` |
| `format` | ✔ | delegates |
| `test` — the `tests/` walk, the `fail_` convention | ✔ | delegates |
| the cell model: `manifest.json`, `*.gene.code`, organelle aliases, mock mode | — | ✔ |
| generating `main.code` from those | — | ✔ |

Your Euglena app **is** a `code` project, and nothing here fences it off:
`code list`, `code format`, `code build main.code --target wasm`, reading the
generated entry to see what your manifest and genes actually compile to —
all of it works, and reading `main.code` is the fastest way to learn the
language underneath.

Only `run`, `build` and `test` should go through euglena, because only
euglena knows to regenerate the entry first. In a directory with no
`manifest.json` they don't even try — see
[run and build need a manifest](#run-and-build-need-a-manifest).

## Install

The recommended way is via [`cdlvsm`](https://github.com/codelovesme/cdlvsm-cli),
the package manager for codelovesme CLI tools:

```bash
cdlvsm install euglena
cdlvsm install code      # euglena runs apps through the code interpreter
```

This gives you `cdlvsm euglena <command>` (dispatched through `cdlvsm`) — by
design there's **no bare `euglena` command** unless you pass `--link`:

```bash
cdlvsm install euglena --link   # also get a bare `euglena` on PATH
```

Or install directly from a release, which does put a bare `euglena` on PATH:

```bash
curl -sSf https://raw.githubusercontent.com/codelovesme/euglena/main/install.sh | sh
```

Linux x86_64 only, for now. Examples below use `cdlvsm euglena` — drop the
`cdlvsm ` prefix if you installed with `--link` or `install.sh`.

## Usage

```
cdlvsm euglena init <name> [--web|--service]  scaffold a new app in ./<name>
cdlvsm euglena run [app]                run the app (default: this directory)
cdlvsm euglena build [app] [options]    compile to a native binary (or a module)
cdlvsm euglena test                     run this project's fixtures (wraps `code test`)
cdlvsm euglena format [--check] [path...]   the canonical layout (wraps `code format`)
cdlvsm euglena install                  install every organelle the manifest declares
cdlvsm euglena install <name> [--as <alias>]  install one, and declare it in the manifest
cdlvsm euglena install <name> --gene    install a shared gene, and declare it
cdlvsm euglena uninstall <alias>        drop the alias, and the module if unreferenced
                                        (or a gene, by its name)
cdlvsm euglena list                     declared organelles, and whether each is installed
cdlvsm euglena doctor                   check the interpreter, project, and organelles
cdlvsm euglena code set <path>          point euglena at a specific `code` binary
cdlvsm euglena code show
cdlvsm euglena code clear
```

`init --web` scaffolds an app that runs in a browser: a manifest that says so
(which is what makes `install` fetch the archive rather than the library), a
page to load the module into, and a gene that draws instead of one that
answers. It does **not** write the page's half of the browser organelles —
`code build --target wasm` emits that beside the module it built, so the two
halves are always the same age.

`init --service` scaffolds one that listens on its own port, for a machine
or a container rather than a host: `net_server` configured from `${HOST}`
and `${PORT}`, a gene that answers `Ping`, a server gene that starts
listening, a `.env` for running it here (`127.0.0.1:8090`, gitignored), and
a `Dockerfile`:

```bash
cdlvsm euglena init api --service && cd api
cdlvsm euglena install
cdlvsm euglena build --release        # build/api: modules linked in, nothing to copy beside it
docker build -t api .
docker run -p 8080:8080 -e MONGO_URI=… api
curl -d '{"_class":"Ping","value":1}' localhost:8080/api
```

The release binary links every module in, so it runs from wherever it is
copied: the image is `debian:trixie-slim`, certificates, a user that is not
root, and the binary. Nothing is built inside it, and nothing secret goes
into either, since every `${VAR}` is read when the binary starts; the image
sets `HOST=0.0.0.0` and `PORT=8080`, and a deployment passes the rest. An
application that needs more beside it adds a `COPY` of its own. The base
needs a glibc at least as new as the machine that built the binary.

`install` with no name is what a fresh checkout runs: the manifest is the
list, and everything it names is fetched — once per *module*, so two aliases
on one module are one download, and `mock-organelles` counts too. A literal
path is skipped, having nothing to fetch. One failure does not stop the rest.

With a name, it also keeps the manifest in step, which is the whole reason it
wraps `code install`. A module already declared is not declared twice — that
would be a second organelle, and a module has state, so two names are two of
them; ask for that with `--as`. An alias already naming something else is
refused rather than repointed, since every `send ... to <alias>` means it.

Either way the manifest says which bytes to fetch: an app whose `"runtime"`
is `"web"` gets the browser's archive rather than the machine's library,
since a page has no way to open one and links the other in. Nothing to pass —
the app already said what it is.

`run`, `build` and `test` all take `-v` / `--verbose`, which prints the
generated entry and the exact `code` command euglena hands it to.

```
build options:
  -r, --release                         -O2; the default is unoptimized
  -t, --target exe|shared|static|wasm   default exe — shared/static make this cell
                                         linkable as another cell's organelle
  -o, --output <path>                   where to write it (default: build/<name>)
```

```bash
cdlvsm euglena init app
cd app
cdlvsm euglena run    # just works — no code-path setup needed, see below
```

### Finding `code`

`run`/`build`/`test`/`format`/`install`/`uninstall` shell out to the `code`
interpreter. euglena finds it automatically: if you haven't pinned a path,
it uses cdlvsm's `cdlvsm-code` shim from your `PATH` — no extra setup needed
after `cdlvsm install code`. Either way it's version-checked: euglena
generates syntax that only parses on **code >= 1.8.0**, so a stale binary is
refused by name up front rather than failing as a parse error partway
through a generated file. `euglena doctor` reports what was found and why.

It deliberately looks only for `cdlvsm-code`, never a bare `code` — on Linux
`code` is VS Code's own CLI, and euglena won't risk invoking that.

If your `code` came from somewhere other than cdlvsm (a direct `install.sh`,
a dev build, `cdlvsm install code --link`), point euglena at it explicitly
(stored in `~/.config/euglena-cli/code_binary_path`):

```bash
cdlvsm euglena code set /path/to/your/code
cdlvsm euglena code show      # what's configured
cdlvsm euglena code clear     # go back to cdlvsm-code discovery
```

### App layout

`euglena init myapp` creates:

```
myapp/
  manifest.json          cell name + organelles + genes
  src/nucleus.gene.code  boot gene (any src/*.gene.code is auto-linked)
  tests/nucleus.code     a starter fixture for `euglena test`
  .code/lock.json        marks the project root — where `install` installs into
  .gitignore             .code/modules/, .code/genes/, main.code, build/
  main.code              GENERATED on first run/build/test — not written by init
```

`main.code` is regenerated from `manifest.json` + `src/*.gene.code` on every
`run`/`build`/`test` and gitignored; euglena refuses to touch one that
doesn't carry its `| GENERATED` header, so a hand-written entry is never at
risk.

Its second line is a **stamp** — the euglena that wrote the file, and the
SHA-256 of everything below:

```
| GENERATED — do not edit. Modify manifest.json or src/*.gene.code instead.
| euglena 0.2.0 · body sha256:1f0c…
```

The header says euglena owns the file; the stamp is what lets `euglena
doctor` tell apart the two states it can't:

- **stale** — the entry still matches its own stamp, but `manifest.json`,
  a gene, or `.code/lock.json` has moved on since. Harmless: the next
  `run`/`build`/`test` regenerates it. Worth reporting because a plain
  `code run .` in that directory would quietly execute the *old* entry.
- **edited by hand** — the body no longer matches its stamp, so someone
  changed a generated file and the next `run`/`build`/`test` will throw
  that work away. This one fails `doctor`; move the change into
  `manifest.json` or a gene.

### run and build need a manifest

`run` and `build` are for cells. In a directory with no `manifest.json`
they stop and point at `code` rather than passing the path through — a
plain `code` project or a lone `.code` file is `code`'s job, and
`euglena run` being a second spelling of `code run` on some inputs but not
others helped nobody:

```
$ cdlvsm euglena run
euglena: '.' is not a Euglena app — no manifest.json in /home/you/scratch.

euglena runs and builds cells: manifest.json + src/*.gene.code.
For a plain code project or a lone .code file, use code directly:
  cdlvsm code run .
To make this directory a Euglena app: cdlvsm euglena init <name>
```

The other direction stays open, and is worth using: a Euglena app **is** a
`code` project. `code list`, `code format`, reading `main.code` to see what
your manifest and genes actually compile to — all of it works. Only
`run`/`build` should go through euglena, so the entry is regenerated first.

### Organelles

An organelle is a `code` native module, declared in `manifest.json` by
**module name** — not a path:

```json
{
  "name": "myapp",
  "organelles": {
    "con": "console",
    "srv": { "module": "http_server", "config": { "port": "${PORT}" } }
  }
}
```

```bash
cdlvsm euglena install console        # code install console, then declares "console": "console"
cdlvsm euglena install http_server --as srv
cdlvsm euglena list                    # each alias, and whether it's installed
cdlvsm euglena uninstall srv           # the ALIAS — `code uninstall` is the one taking a module name
```

`install` fetches the module via `code install` (bytes land in this project's
`.code/modules/`, pinned by sha256 in `.code/lock.json`) and records the
alias. At generate time euglena checks the module name against that lockfile
and writes `link "console" as con`. A declared organelle with no lock entry
fails generation with the fix: `euglena install <name>`.

**A gene links the organelles it uses**, by their modules' names:

```code
link "mongodb" as store

Keep { value ∈ Any } =>
    send Store { key = "one", value = value } to store get kept
    return kept
```

One module is one in the whole application, whichever gene links it, so this is
the `store` the manifest configured, and a gene can be read, checked and built
alone. Call it what the manifest calls it: where the two would not be the same,
the entry says under the gene's link that it is to use the application's:

- a module the manifest declares twice (`"ai"` and `"ears"`, both `localai`):
  the second is a `link new`, and each gene gets the one it calls by its name;
- an organelle in its mock (`EUGLENA_MOCK_MODE`), or in its `hosted` stand-in;
- one linked by a path.

```code
link "src/voice.gene.code" as voice_gene
    use ears for ears
```

`install` / `uninstall` / `list` are `cdlvsm`'s and `code`'s three words, on
purpose — one vocabulary across the family. What differs is the argument, and
it has to: `code uninstall` takes a module name, `euglena uninstall` takes the
alias the manifest is keyed by and `euglena list` prints. `uninstall` needs
**code >= 1.3.0**, the release those names landed in.

A reference containing `/` or ending `.so`/`.code` is treated as a literal
path instead — an escape hatch for a vendored or locally-built organelle.

A `config` block, if given, becomes `send <Setup> { … } to <alias> get
_cfg_<alias>` right after the links, with a question about a failure under it,
so an organelle that could not be set up does not end the application — where `<Setup>` is the particle the
module names for its configuration (`Config` for most, `Listen` for
`http_server`), read from its `module.json` via `.code/lock.json`. A
`config` block on a *stateless* module (`crypto`, `strings`, …) is a
generation error — those take their parameters per call. A literal-path
organelle names its own setup particle in the entry (`"setup": "Config"`),
since there is no lockfile row to read.

### Genes

An organelle is `code`'s: a native artifact with an ABI, reached through an
alias. A **gene** is euglena's: `.code` source. Who uses one links it by its
file, an application's own or an installed one alike:

```code
link "tasks.gene.code" as tasks_gene
link "../.code/genes/palette.gene.code" as palette_gene

Draw =>
    send Palette to palette_gene get colours
    return Drawn { colours = colours }
```

So a shared palette, a shared clock, a shared anything is written once and
installed, rather than copied into every application that wants it. The entry
links every gene of the application, so one that only hears events is there too.

```json
{
  "name": "myapp",
  "organelles": { "dom": "dom" },
  "genes": ["palette"]
}
```

```bash
cdlvsm euglena install palette --gene   # fetch it, and declare it
cdlvsm euglena install                  # a fresh checkout: every gene the manifest names
cdlvsm euglena uninstall palette        # undeclare, unpin, remove
```

`--gene` is only needed the first time. Once `manifest.json` declares it,
`euglena install palette` means the gene.

**Source, not a compiled artifact, and that is not a compromise.** A
`.so`/`.a`/`.wasm` stands behind a wall of its own: what it needs of the
application it would have to ask its host for. Source also has no
per-platform matrix — one file serves a native build, a browser build and a
held one alike.

The genes that ship today:

| gene | what it is | links, and what an application does with it |
|---|---|---|
| `palette` | the workspace's colours, both themes, read from `ui:theme` | `storage` |
| `diagram` | a flow of steps drawn as a `dom` value — boxes left to right joined by arrows, widths by duration, colours by outcome; Mermaid's flowchart look with nothing to parse | the `palette` gene (`Palette`); `DiagramFlow { steps } → Node { value, styles }` |
| `outbox` | changes not yet at the service: a line sent one at a time, kept through no network and a reload, with one word — saving, saved, failed — for the toolbar | `storage`, `json`, `timer`, `arrays`; a gene of the application's `src/outbox_sender.gene.code` that answers `OutboxDeliver { item }` takes the place of the stand-in `outbox_sender` that comes with it; `OutboxChanged` is emitted for whoever draws it; `OutboxDelivered` / `OutboxRejected` / `OutboxUndelivered { id }` called from wherever answers land |
| `ui` | the workspace's components — buttons, icon buttons, the bin that asks first, segmented tabs, chips, fields, cards with a meaning stripe, section heads, the status line, empty states, a dialog and a confirm popup, bars and sparklines — and `UiBaseStyles`, the one stylesheet for all of them; pure: values and presses in, a `dom` element out | the `palette` gene (`Palette`, `Metrics`); every handler `Ui…`; an app renders `styles = UiBaseStyles + its own` |
| `where` | where the reader is — the place, the open page, a search — in one record of the application's, kept on the device per reader, so it opens again where it was left after the phone has thrown it away; a page added later is kept with it | `storage`, `json`; the application draws its page from that record alone and calls `WhereBack { app, start } → WhereWas { where }` as it wakes and `WhereKeep { app, where }` in its Draw |
| `versions` | a stored program (a rule, a saved plasmid) keeps every version: saving adds one and deactivates the last, deleting deactivates, restoring makes an old source the new active version; each records `created_at` | `VersionsRead { name } → VersionsHeld { versions }` and `VersionsWrite { name, versions } → VersionsWritten` in a gene of the application's called `src/versions_store.gene.code`, which takes the place of the stand-in `versions_store` that comes with it and keeps them in memory |
| `migrations` | a change to what an application has kept (a field renamed, stored programs in a new writing), done once: at the first start of a new version the steps nobody took yet are taken in order, each written down as it is done; one that fails is taken again | `MigrationsWanted → MigrationsAre { ids }`, `Migrate { id } → Migrated { note }`, `MigrationsRead → MigrationsHeld { done }` and `MigrationsWrite { done } → MigrationsWritten` in `src/migration_steps.gene.code`, which takes the place of the stand-in `migration_steps`; the application sends `MigrationsRun` when its store is open |

A gene owns a prefix (`Outbox…`) rather than a plain word an application is
likely to have: an event is heard by everyone who handles its name.

Installing a gene installs the genes it links. One that needs something only
an application can say comes with a stand-in for it, a gene too, so that it can
be read, checked and built without one. An application's own gene of that name
in `src/` is used instead of the stand-in.

Genes live in this repository (`genes/*.gene.code`), are published as release
artifacts beside the CLI, and carry euglena's own version: an application
holding euglena 0.3.0 and `palette 0.3.0` never has to ask whether the two
agree. `install` fetches the metadata, checks the bytes against the sha256 it
publishes, writes them to `.code/genes/`, side by side, and pins them in
`.code/lock.json` — in a `genes` section of its own, beside but not among the
modules, because the two are different kinds of thing.

At generate time euglena verifies the installed bytes against that pin again
— a gene edited in place is refused, not quietly compiled in — and links the
installed ones **before** `src/*.gene.code`, but for one that is given a gene
of the application's. The pin is written into the entry as a comment:

```
| gene palette@0.3.0 sha256:81373a59b1c2
link ".code/genes/palette.gene.code" as palette_gene
link "src/nucleus.gene.code" as nucleus_gene
```

That line is what makes a republished gene visible. Without it the entry
would name only a *path*, so a gene rebuilt at the same version would leave
the generated text identical and every application would go on reporting "up
to date" while compiling in bytes that had changed. The digest is part of the
body, so the stamp covers it and `doctor` says STALE the moment a pin moves.

#### What a gene says about itself — and a saved plasmid

A gene's `.gene.json` is its **package description**. The same description
serves a program saved as data and attached at runtime as a plasmid (a Home
rule, a Mike saved program): what is reusable about a program does not
depend on whether it lives in a file or in a database.

```json
{
  "schema": 1,
  "id": "euglena/outbox",
  "name": "outbox",
  "title": "Outbox",
  "purpose": "Keeps changes that have not reached the service yet …",
  "version": "0.9.0",
  "asset": "outbox.gene.code",
  "sha256": "…64 hex…",
  "bindings": { "required": ["arrays", "clock", "json", "store"], "dynamic": [] },
  "handlers": [{ "class": "OutboxPost", "fields": ["item"] }, …],
  "triggers": [{ "kind": "manual" }]
}
```

- **`id`** is the package's identity and never changes: not with a new
  version, a new `title`, or someone renaming their saved copy. `name` is
  the file/registry name, `title` the one for people.
- **`version` + `sha256`** say which bytes. Changing the source is a new
  digest, and a description never describes bytes it was not made from:
  `euglena describe --check` and `install` refuse a mismatch rather than
  re-deriving the digest to make it pass. A digest proves bytes, not
  authorship, correctness or the right to run them.
- **`bindings.required`** are the names the source emits to without linking
  them — what the application must provide (`Offer`, ticket 153). Read from
  the parsed source (`code handlers`' `emits`, Code ≥ 2.26.0), never guessed
  from text. They are requirements, not permissions, and carry no service
  configuration. `dynamic` lists names that hold an address at runtime and
  are not organelles. No `bindings` at all means they were never declared
  (an older `code` cannot report them) — unknown, not "none".
- **`handlers`** are the particles it answers; **`triggers`** (`manual`,
  `event { class }`, `timer { at | every, once? }`) say how it is meant to
  be started. A trigger is a declaration: reading one subscribes to
  nothing, and does not mean the application can deliver it.

`euglena describe genes/outbox.gene.code --meta genes/outbox.meta.json
--version 0.9.0` writes it: the facts from the source and its bytes, the
rest (`id`, `title`, `purpose`, `triggers`, `bindings.dynamic`) from the
author's meta file. `euglena describe <source> --check <description>` says
whether a description describes a source — the digest must match, and
every name the source needs must be required (a required name the source
never uses is a note, not an error).

**A legacy description** — no `schema`, every `.gene.json` before 0.9.0 —
installs exactly as it always did. Its `id` is `euglena/<name>`, from the
one fact it has, so it is the same on every read; nothing is invented for
the bindings and purpose it never declared. A `schema` newer than this
euglena reads, a malformed field, or a field that belongs to someone's
saved copy (below) is refused at `install` before anything is written, and
the pin already in `.code/lock.json` stays as it was. Unknown fields are
kept. The installed description lands beside its bytes, in
`.code/genes/<name>.gene.json`.

**A package is not a saved copy.** One owner's saved program is an
*instance* record that holds a package:

```json
{ "instance": "…", "owner": "…", "name": "my evening reminder",
  "conversations": ["…"], "memory": ["…"],
  "loaded": { "id": 4, "version": 2, "hash": "sha256:…" },
  "package": { …the description… }, "source": "…" }
```

The instance has its own identity and its own `name` (renaming it changes
neither its instance id nor the package `id`). Who made it, from which
conversation, its memory links, whether it is on, and what is loaded now
are the instance's. `loaded` is what the `interpreter` module reports
(`Status`: runtime `id`, `version`, `hash`) and is compared with the stored
source's digest — a stale record is not proof of what runs. Sharing or
reinstalling passes on `package` and `source` only; a description holding
`owner`, `creator`, `conversations`, `memory`, `loaded`, `active`,
`enabled`, `access`, `state` or `instance` is refused. Where instances are
kept (a database, a file) is the application's; the `versions` gene keeps
their history.

`EUGLENA_GENE_RELEASE` points the registry somewhere else — a directory on
disk (`file://…`) is how a gene is tried before it is published.

### One app, held or alone

An application that may be run on its own **or** held inside a host has one
thing it cannot settle at build time: its door. Alone it opens a port; held
it must not, because a thread that outlives the application cannot be
unloaded, and an application that cannot be unloaded never gives its memory
back.

`"hosted"` names the stand-in to link instead when it turns out to be held:

```json
"organelles": {
  "net": { "module": "net_server", "hosted": "membrane",
           "config": { "port": "${PORT}" } }
}
```

One manifest, both lives. The alias is the same, the particles are the same,
the `config` block is the same — **no gene changes anything**. Only the
organelle behind the name differs: a build that is to be held
(`euglena build --target shared`) links the stand-in, every other the module.

Both sides have to answer the same setup particle, since one `config` block
is emitted for whichever gets linked; a mismatch is a generation error rather
than a surprise in whichever of the two lives you did not test.

`${VAR}` in a `config` value interpolates from the environment (loaded from
a `.env` file next to `manifest.json`, if present) — so secrets stay out of
version control. `EUGLENA_MOCK_MODE=true` (optionally scoped with
`EUGLENA_MOCK_TYPES=type1,type2`) overlays a `mock-organelles` block onto
`organelles` in memory, for local/test runs — nothing here has an
equivalent in `code` itself.

## Requiring a `code` version

euglena refuses a `code` older than **1.8.0**, because that is what the
syntax it *generates* needs. What your *app* needs is a different question —
a module handler, a field, a particle that only exists from some version on —
and it is the app's to state:

```json
{
  "name": "myapp",
  "code": ">=1.5.0",
  "organelles": { "srv": { "module": "http_server", "config": { "port": "${PORT}" } } }
}
```

`run`, `build` and `test` then refuse anything below **the higher** of
euglena's own baseline and this field, and the error says which of the two
asked, since the fix differs:

```
euglena: found Code v1.8.0 at '/home/you/.local/bin/cdlvsm-code',
but this needs >= v1.9.0, which is what this app's manifest.json asks for.
```

(There is a third input — a floor for a subcommand newer than the baseline —
but nothing needs one today: the 1.8.0 baseline is above every version that
introduced a command euglena delegates to.)

Only a minimum is expressible — `"1.5.0"` and `">=1.5.0"` mean the same
thing, and carets, tildes and ranges are refused by name. A `code`
requirement only ever moves forward, so the other spellings would describe a
situation that does not arise.

## Building from source

```bash
cargo build --release    # ./target/release/euglena
cargo test
```

Depends only on `clap` and `serde_json` — no LLVM, no build-time dependency
on the `code` language (it invokes the `code` binary at runtime). The
real-run integration tests are gated behind `EUGLENA_TEST_CODE_BIN=/path/to/code`
(CI has no `code`); point it at a `code` >= 1.8.0 binary to run them.

## License

GPL-3.0-or-later — see [LICENSE](./LICENSE).

### Browser shell dependency checks (unreleased)

A browser shell declares its hosted projects in `manifest.json`:

```json
"guests": ["../auth-web", "../todo-web"]
```

Paths are relative to the shell project. `euglena doctor` compares every guest's
real organelle module references with the shell's references, regardless of alias
names, and reports each missing guest/alias/module. `doctor --guest ../other-web`
adds a project for this check without changing the manifest. Guest manifests are
read without loading their `.env` files or mock overlays. Missing or malformed
guest declarations fail the check. Wasm builds enforce declared guests before
entry generation; deployment should also run the shell's doctor when a guest
changes. Keep the list current when registering a hosted application.

Doctor also audits existing module/gene pins (unreleased, ticket 106). A pin no
longer declared by real/mock organelles, hosted stand-ins or genes produces an
advisory warning; no bytes or lock entries are deleted. Declared hosted guests
with a newer stable numeric module version than the shell also warn. Unknown
version forms are not ordered, and ordering does not establish compatibility.
Malformed lock JSON/sections fail the audit. Warnings retain a successful exit
when the other checks pass, with a summary that acknowledges the warnings.
