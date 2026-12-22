import { defineConfig } from "blume";
import { cloudflare } from "blume/deploy";

export default defineConfig({
  title: "eths",
  description: "The CLI eths and the library ethscriptions-sdk, to inscribe, read, and validate Ethscriptions.",
  // Blume also takes the favicon from this file.
  logo: "/icon.svg",
  basePath: "/docs",
  content: {
    root: "../docs",
  },
  github: {
    owner: "tunnckoCoreHQ",
    repo: "ethscriptions-rust",
    branch: "master",
    dir: "site",
  },
  theme: {
    accent: "#22d3ee",
    background: "#050b1a",
    mode: "dark",
    toggle: false,
  },
  navigation: {
    actions: [{ href: "/", label: "Docs" }],
  },
  footer: {
    copyright: "Released under the MPL-2.0 License.",
    links: [
      { label: "ethscriptions", href: "https://crates.io/crates/ethscriptions" },
      { label: "ethscriptions-sdk", href: "https://crates.io/crates/ethscriptions-sdk" },
    ],
  },
  agents: {
    llmsTxt: {
      details:
        "Use eths to work with Ethscriptions from a terminal or a script: read one, list them, check if content is already inscribed, estimate the cost, and inscribe. Install it with `cargo install --locked ethscriptions`. The output is JSON, and most commands read stdin. Run `eths inscribe` with `--dry-run` first, because a real inscription costs ETH and nobody can undo it. A Rust program uses the library `ethscriptions-sdk`.",
    },
  },
  deployment: cloudflare({
    output: "static",
    site: "https://ethscriptions-rust.wgw.lol",
  }),
});
