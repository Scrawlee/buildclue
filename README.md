# sitescout

Give it a repository, it tells you how to build, run and test the site inside: which folder, which framework, which commands, where the result lands, which Node version.

```console
$ npx sitescout ~/code/acme
Vite
  folder   .
  install  corepack enable && pnpm install --frozen-lockfile
  build    pnpm --filter @acme/web... run build
  output   apps/web/dist
  node     24
  dev      cd apps/web && pnpm run dev  (http://localhost:5173/)
  test     cd apps/web && pnpm run test  (Vitest)
  env      VITE_API_KEY
```

It only reads files: nothing is installed or executed. Packages for [JavaScript](#javascript), [Python](#python), [Go](#go) and [Rust](#rust) run the same code, so they give the same answers, and there is a [command](#any-other-language) for everything else.

## What it does

- **Finds the project.** In a monorepo, an app is preferred to the library, its tests and its examples. `--all` lists every site.
- **Reads the real settings.** `outDir` in `vite.config.ts`, `outputPath` in `angular.json`, `--out-dir` in the build script, even through `path.resolve(__dirname, ...)` or a script that calls another. A value computed by code is reported, not invented.
- **Knows the package manager.** npm, pnpm, Yarn (1 and later) and Bun, workspaces, Turborepo, Nx, and the old lockfiles that the latest pnpm refuses.
- **Picks a Node version** that suits `.nvmrc`, `engines`, `mise.toml`, Volta and every locked dependency.
- **Trusts your hosting file.** `netlify.toml`, `vercel.json`, `wrangler.toml` and `firebase.json` win over guesses, then the folder a GitHub Pages workflow deploys.
- **Warns, and says what to change**, when a framework would render on a server: the file, the setting, the package to add. Also when the site has no `index.html` or a tool is missing.
- **Starts and tests it.** The development server with its address, and each test suite with a command that runs once and ends.
- **Lists what to fill in**: the variables of `.env.example`, by name. The detection never reads a real `.env`.
- **Finds what runs beside it**: the database or the API of `docker-compose.yml`, with their ports and the command that starts each one.
- **Translates redirects and headers.** Those of Netlify, Vercel, Cloudflare and Firebase come out in one syntax. A rule that only one host can follow gives a warning.
- **Shows its sources**: the file each value was read in.

## Check a built site

A build that succeeds can still make a broken site. `sitescout check` looks at the folder before it is published:

```console
$ npm run build && npx sitescout check
error    /logo.PNG is named logo.png: capital letters count on a web server.
         index.html:12 (and 8 more)
error    A link goes to /pricing, which is not in the site.
         index.html:31
error    A Stripe secret key can be read by everyone. Revoke it, then keep the new one on a server.
         assets/index-4f2a.js:1
dist: 3 errors, 0 warnings
```

It finds a missing home page, scripts, styles and images that are not there, broken links, a wrong base path, addresses of your own machine, published keys and private files (`.env`, `.git`). It exits with 1 when there is an error, so it can stop a deployment. `--base /docs/` when the site will not be at the top of a domain, `--json` for code.

Other sites are not visited, and a link that only a script makes is not seen. Keys are shown by their first characters only.

| | |
|---|---|
| JavaScript | `checkDirectory('dist', { basePath })` from `sitescout/node`, `check(files, { paths, basePath })` |
| Python | `check_directory("dist", base_path=...)`, `check(files, paths=...)` |
| Go | `CheckDir("dist", CheckOptions{})`, `CheckFS`, `Check` |
| Rust | `check(&Build::read_dir("dist")?, &CheckOptions::default())` |

Each problem has a `code`, a `severity` (`error` or `warning`), a `message`, the `file` and `line` of the first place, its `target`, and in how many `files` it is.

## Compare a machine with a project

A repository just cloned, a test machine, a CI runner: `sitescout doctor` says what is missing before anything fails.

```console
$ npx sitescout doctor
error    package.json asks for Node >=26, and this is Node 22.24.0. Node 26 suits it.
error    The dependencies are not installed.
fix      npm ci
error    Nothing answers on port 5432, where db should be.
fix      docker compose up -d db
warning  DATABASE_URL, API_KEY have no value: set them in .env.
fix      cp .env.example .env
```

It looks at the tools and their versions, the package manager, the dependencies, the environment variables, the services of the Docker Compose file and the port of the development server. It exits with 1 when there is an error. The only commands it runs are those that print a version, such as `node --version`. To know which variables are filled in, it reads `.env`, and never shows a value.

| | |
|---|---|
| JavaScript | `diagnoseDirectory('.')` from `sitescout/node` |
| Python | `diagnose_directory(".")` |
| Go | `DiagnoseDir(ctx, ".", Options{})` |
| Rust | `diagnose(&tree, &options, &Machine::inspect(".", &needs(&tree, &options)?))` |

For another machine, `needs` tells what to look at, and `diagnose` takes what was found.

## Explain a failed build

`sitescout explain` reads the output of a build that failed, and says why in one sentence:

```console
$ npm run build 2>&1 | npx sitescout explain
error    src/main.tsx imports ./App.tsx, which is not there. Check its name: capital letters count here, not on macOS or Windows.
         src/main.tsx:4
line 8   [UNRESOLVED_IMPORT] Could not resolve './App.tsx' in src/main.tsx
```

It knows the usual failures of npm, pnpm, Yarn, Bun, pip, Bundler, TypeScript and the frameworks: lockfile out of date, wrong Node, missing package, script, file or environment variable, conflict of versions, not enough memory, `window` used during the build, broken links... For the others, it gives the first error of the output. Keys and passwords are hidden, and nothing is sent anywhere.

`explain(output)` does the same in JavaScript, Python and Rust, `Explain(output)` in Go. Each cause has a `code`, a `message`, the `file` and `line` to look at, the `excerpt` that says it, and a `fix` when one command solves it. The most likely cause comes first.

## Who it is for

- **A developer** who opens an unknown repository: what to install, what to start, at which address, which variables are missing.
- **A tester**: the unit and end-to-end suites, what they need first, and a server to try the site by hand. Then, what is broken in the built site, or why the build failed.
- **A host of static sites**: the build, its result, the redirects and headers to follow, and a message its author can act on when the project is not ready or its build fails.

It does not plan servers or containers.

## JavaScript

```sh
npm install sitescout
```

```js
import { detectDirectory } from 'sitescout/node';

const site = await detectDirectory('./my-project');
site.framework.id;  // 'astro'
site.buildCommand;  // 'npm run build'
site.outputDir;     // 'dist'
```

It has no dependencies: the code is WebAssembly, which runs the same on every system. In a browser or at the edge, give the contents of the files:

```js
import { detect } from 'sitescout';

const site = await detect({ 'package.json': '...', 'vite.config.ts': '...' });
```

For a remote repository, one listing and a few reads are enough:

```js
import { detect, filesToRead } from 'sitescout';

const paths = await listRepository();
const files = {};
for (const { path } of await filesToRead(paths)) files[path] = await readFile(path);
const site = await detect(files, { paths });
```

Runtimes that only accept compiled modules, such as Cloudflare Workers, load it themselves:

```js
import module from 'sitescout/sitescout.wasm';
import { createDetector } from 'sitescout/core';

const { detect } = await createDetector(module);
```

## Python

```sh
pip install sitescout
```

```python
import sitescout

site = sitescout.detect_directory("./my-project")
site.framework.id   # 'astro'
site.build_command  # 'npm run build'
site.output_dir     # 'dist'
```

`detect(files, paths=...)` and `files_to_read(paths)` work without a disk. It is a compiled extension, typed, for Python 3.10 and later; the GIL is released during a detection.

## Go

```sh
go get github.com/scrawlee/sitescout/go
```

```go
import sitescout "github.com/scrawlee/sitescout/go"

site, err := sitescout.DetectDir("./my-project", sitescout.Options{})
if errors.Is(err, sitescout.ErrNoSite) {
	// Nothing to build here.
}
fmt.Println(site.BuildCommand) // npm run build
```

`DetectFS` takes any `fs.FS`, and `Detect` contents in memory. No cgo and nothing to install: the code is embedded as WebAssembly and run by [wazero](https://wazero.io), its only dependency. Calls can run at the same time.

## Rust

```sh
cargo add sitescout --no-default-features --features fs
```

```rust
use sitescout::{Options, Tree, detect};

let tree = Tree::read_dir("./my-project")?;
if let Some(site) = detect(&tree, &Options::default()) {
    println!("{:?} -> {:?}", site.build_command, site.output_dir);
}
```

`Tree::from_paths`, `files_to_read` and `insert` do the same without a disk.

## Any other language

`sitescout --json <folder>` prints the result as one object, and exits with 1 when there is no site.

## The result

The names are those of JavaScript and of the JSON; Python and Rust write `project_dir`, Go `ProjectDir`.

| Field | |
|---|---|
| `framework` | `id` for code, `name` for people |
| `projectDir` | Folder of the project's own files |
| `rootDir` | Folder to run the commands in (the workspace root in a monorepo) |
| `installCommand`, `buildCommand` | For `sh`. Both `null`: the files are the site |
| `outputDir` | Where the site lands, relative to `rootDir` |
| `basePath` | The site expects to be under this path, such as `/docs/` |
| `packageManager` | `name` and `version` |
| `nodeVersion` | A major |
| `tools` | What the commands need: `node`, `python`, `hugo`... |
| `dev` | `command` starts the development server, `url` is its address when known |
| `tests` | One per suite: `id`, `name`, `kind` (`unit` or `end-to-end`), `command`, `setupCommand` |
| `env` | `name`, `file`, and `hasExample`: without an example value, it has to be filled in |
| `services` | One per service of Docker Compose, without the site: `name`, `image`, `port`, `command`, `file` |
| `redirects` | `from`, `to`, `status` (200: a rewrite) and `force`, for when the site has a file at that address. `*` is the end of the address and `:name` one part of it, put back by `:splat` and `:name` |
| `headers` | `path`, in the same syntax, and `values` by header name |
| `hostingFile` | The hosting file some values come from |
| `sources` | The file each value was read in, by field. What is missing is the usual value of the framework |
| `confidence` | `high`, `medium` or `low` |
| `warnings` | `code` for code, `message` for people, `fix` with the `command`, `file` and `code` that solve it |

## Options

| Option | |
|---|---|
| `root` | Look at this folder only |
| `nodeVersions` | Node majors your machine has, preferred first. Default: 24, 26, 22, 20, 18 |
| `tools` | Tools your machine has. A project that needs another one gets a warning; without Bun, npm is used |

## Running the commands

The commands come from the project: its scripts and hosting files are code its author wrote. sitescout quotes the names and folders it adds, but running the result is running that project. Do it in a sandbox.

## What it recognises

**Node:** Analog, Angular, Astro, Create React App, Docusaurus, Eleventy, Ember, esbuild, Expo, Farm, Gatsby, Hexo, HonKit, Next.js, Nuxt, Parcel, Preact CLI, Quasar, Qwik City, React Router, Remix, Rsbuild, Rspack, Rspress, Slidev, SolidStart, Stencil, Storybook, SvelteKit, TanStack Start, Vike, Vite, VitePress, Vue CLI, VuePress, Waku, webpack

**Others:** Blazor WebAssembly, Dioxus, Elm, Flutter, Hugo, Jekyll, Jupyter Book, Lume, mdBook, MkDocs, Pelican, Quarto, Sphinx, Trunk, Zensical, Zola, plain files, and the web exports of Godot and Unity

The output folder was checked on real builds (Node 22, December 2026) for Analog, Angular, Astro, Docusaurus, Eleventy, Gatsby, Hexo, Next.js, Nuxt, Qwik City, React Router, Rsbuild, Rspack, Rspress, Slidev, SolidStart, Stencil, SvelteKit, TanStack Start, Vike, Vite, VitePress, Waku, Hugo, MkDocs, Sphinx and Zensical. The others follow their documentation.

## Contributing

A wrong answer is a bug: open an issue with the output of `sitescout --json` and the config files involved. A framework is usually one line in `crates/sitescout/src/node/frameworks.rs` and one test.

```sh
cargo test                                        # the detection
(cd npm && npm run build && npm test)             # also writes the WebAssembly the Go module embeds
(cd go && go test ./...)
pip install ./python pytest && pytest --import-mode=importlib python/tests
```

`fixtures/` holds answers that every language must give. After a change that is meant to alter them: `UPDATE_FIXTURES=1 cargo test`.

## License

MIT
