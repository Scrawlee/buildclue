//! What each framework is called, builds with, and where its site lands.

/// A framework and its usual build.
pub struct Framework {
    /// The dependency that tells it.
    pub dep: &'static str,
    pub id: &'static str,
    pub name: &'static str,
    /// Its build command, without the package runner.
    pub cli: &'static str,
    /// Its usual output folder.
    pub out: &'static str,
    /// Options of the command line that change the output folder.
    pub out_flags: &'static [&'static str],
    /// Its config file, and the keys that set the output folder and the
    /// path the site is served under.
    pub config: &'static str,
    pub out_key: &'static [&'static str],
    pub base_key: &'static [&'static str],
}

const fn framework(
    dep: &'static str,
    id: &'static str,
    name: &'static str,
    cli: &'static str,
    out: &'static str,
) -> Framework {
    Framework {
        dep,
        id,
        name,
        cli,
        out,
        out_flags: &[],
        config: "",
        out_key: &[],
        base_key: &[],
    }
}

impl Framework {
    const fn flags(mut self, flags: &'static [&'static str]) -> Self {
        self.out_flags = flags;
        self
    }

    const fn config(
        mut self,
        config: &'static str,
        out_key: &'static [&'static str],
        base_key: &'static [&'static str],
    ) -> Self {
        self.config = config;
        self.out_key = out_key;
        self.base_key = base_key;
        self
    }

    /// The program of its command line: `astro`, `vite`...
    pub fn bin(&self) -> &'static str {
        self.cli.split(' ').next().unwrap_or("")
    }
}

/// The most specific first: SvelteKit also depends on Vite.
#[rustfmt::skip]
pub const FRAMEWORKS: &[Framework] = &[
    framework("astro", "astro", "Astro", "astro build", "dist")
        .flags(&["--outDir"]).config("astro.config", &["outDir"], &["base"]),
    framework("@sveltejs/kit", "sveltekit", "SvelteKit", "vite build", "build")
        .config("vite.config", &["adapter", "pages"], &["paths", "base"]),
    framework("nuxt", "nuxt", "Nuxt", "nuxt generate", ".output/public")
        .config("nuxt.config", &["nitro", "output", "publicDir"], &["app", "baseURL"]),
    framework("next", "nextjs", "Next.js", "next build", "out")
        .config("next.config", &["distDir"], &["basePath"]),
    framework("@react-router/dev", "react-router", "React Router", "react-router build", "build/client")
        .config("react-router.config", &["buildDirectory"], &["basename"]),
    framework("@remix-run/dev", "remix", "Remix", "remix vite:build", "build/client")
        .config("vite.config", &["remix()", "buildDirectory"], &["remix()", "basename"]),
    framework("@tanstack/react-start", "tanstack-start", "TanStack Start", "vite build", "dist/client"),
    framework("@tanstack/solid-start", "tanstack-start", "TanStack Start", "vite build", "dist/client"),
    framework("@solidjs/start", "solidstart", "SolidStart", "vite build", ".output/public"),
    framework("@analogjs/platform", "analog", "Analog", "vite build", "dist/analog/public"),
    framework("@builder.io/qwik-city", "qwik", "Qwik City", "qwik build", "dist"),
    framework("@qwik.dev/router", "qwik", "Qwik Router", "qwik build", "dist"),
    framework("waku", "waku", "Waku", "waku build", "dist/public")
        .config("waku.config", &["distDir"], &["basePath"]),
    framework("vike", "vike", "Vike", "vike build", "dist/client"),
    framework("gatsby", "gatsby", "Gatsby", "gatsby build", "public")
        .config("gatsby-config", &[], &["pathPrefix"]),
    framework("@docusaurus/core", "docusaurus", "Docusaurus", "docusaurus build", "build")
        .flags(&["--out-dir"]).config("docusaurus.config", &[], &["baseUrl"]),
    framework("vitepress", "vitepress", "VitePress", "vitepress build", ".vitepress/dist")
        .flags(&["--outDir"]),
    framework("vuepress", "vuepress", "VuePress", "vuepress build", ".vuepress/dist")
        .flags(&["-d", "--dest"]),
    framework("@rspress/core", "rspress", "Rspress", "rspress build", "doc_build")
        .config("rspress.config", &["outDir"], &["base"]),
    framework("rspress", "rspress", "Rspress", "rspress build", "doc_build")
        .config("rspress.config", &["outDir"], &["base"]),
    framework("@11ty/eleventy", "eleventy", "Eleventy", "eleventy", "_site")
        .flags(&["--output"]).config("eleventy.config", &["output"], &["pathPrefix"]),
    framework("hexo", "hexo", "Hexo", "hexo generate", "public"),
    framework("honkit", "honkit", "HonKit", "honkit build", "_book"),
    framework("@slidev/cli", "slidev", "Slidev", "slidev build", "dist")
        .flags(&["--out", "-o"]),
    framework("@angular/core", "angular", "Angular", "ng build", "dist")
        .flags(&["--output-path"]),
    framework("@quasar/app-vite", "quasar", "Quasar", "quasar build", "dist/spa")
        .config("quasar.config", &["build", "distDir"], &["build", "publicPath"]),
    framework("@quasar/app-webpack", "quasar", "Quasar", "quasar build", "dist/spa")
        .config("quasar.config", &["build", "distDir"], &["build", "publicPath"]),
    framework("expo", "expo", "Expo (web)", "expo export --platform web", "dist")
        .flags(&["--output-dir"]),
    framework("react-scripts", "create-react-app", "Create React App", "react-scripts build", "build"),
    framework("@vue/cli-service", "vue-cli", "Vue CLI", "vue-cli-service build", "dist")
        .flags(&["--dest"]).config("vue.config", &["outputDir"], &["publicPath"]),
    framework("ember-source", "ember", "Ember", "ember build --environment=production", "dist")
        .flags(&["--output-path", "-o"]),
    framework("@stencil/core", "stencil", "Stencil", "stencil build", "www")
        .config("stencil.config", &["outputTargets", "dir"], &["outputTargets", "baseUrl"]),
    framework("preact-cli", "preact-cli", "Preact CLI", "preact build", "build")
        .flags(&["--dest"]),
    framework("@rsbuild/core", "rsbuild", "Rsbuild", "rsbuild build", "dist")
        .config("rsbuild.config", &["output", "distPath", "root"], &["base"]),
    framework("@farmfe/core", "farm", "Farm", "farm build", "dist")
        .config("farm.config", &["output", "path"], &["output", "publicPath"]),
    framework("vite", "vite", "Vite", "vite build", "dist")
        .flags(&["--outDir"]).config("vite.config", &["build", "outDir"], &["base"]),
    framework("vite-plus", "vite", "Vite", "vp build", "dist")
        .flags(&["--outDir"]).config("vite.config", &["build", "outDir"], &["base"]),
    framework("parcel", "parcel", "Parcel", "parcel build", "dist")
        .flags(&["--dist-dir"]),
    framework("@rspack/cli", "rspack", "Rspack", "rspack build", "dist")
        .flags(&["-o", "--output-path"]).config("rspack.config", &["output", "path"], &["output", "publicPath"]),
    framework("webpack", "webpack", "webpack", "webpack --mode production", "dist")
        .flags(&["-o", "--output-path"]).config("webpack.config", &["output", "path"], &["output", "publicPath"]),
    framework("esbuild", "esbuild", "esbuild", "", "")
        .flags(&["--outdir"]),
    framework("storybook", "storybook", "Storybook", "storybook build", "storybook-static")
        .flags(&["-o", "--output-dir"]),
];

/// What a major of a framework requires of Node, for projects whose lockfile
/// does not say.
pub const ENGINES: &[(&str, u64, &str)] = &[
    ("vite", 5, "^18.0.0 || >=20.0.0"),
    ("vite", 6, "^18.0.0 || ^20.0.0 || >=22.0.0"),
    ("vite", 7, "^20.19.0 || >=22.12.0"),
    ("vite", 8, "^20.19.0 || >=22.12.0"),
    ("astro", 5, "^18.17.1 || ^20.3.0 || >=22.0.0"),
    ("astro", 7, ">=22.0.0"),
    ("next", 15, "^18.18.0 || ^19.8.0 || >=20.0.0"),
    ("next", 16, ">=20.9.0"),
    ("@sveltejs/kit", 2, ">=18.13.0"),
    ("@sveltejs/kit", 3, ">=22.17.0"),
    ("@angular/core", 20, "^20.19.0 || ^22.12.0 || >=24.0.0"),
    ("@angular/core", 21, "^20.19.0 || ^22.12.0 || >=24.0.0"),
    ("@angular/core", 22, "^22.22.3 || ^24.15.0 || >=26.0.0"),
    ("@react-router/dev", 7, ">=20.0.0"),
    ("@react-router/dev", 8, ">=22.22.0"),
    ("@solidjs/start", 2, ">=24.0.0"),
    ("gatsby", 5, ">=18.0.0 <26"),
    ("@docusaurus/core", 3, ">=18.0.0"),
    ("@11ty/eleventy", 3, ">=18.0.0"),
];
