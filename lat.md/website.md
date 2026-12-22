# The site

The site at https://ethscriptions-rust.wgw.lol has a landing page and the docs. Blume builds it from the folder `docs`, and Cloudflare serves the files as static assets. The site has no Worker code.

The project is the folder `site`, with its own `package.json` and lockfile.

- The landing page at `/` is [[site/pages/index.astro]].
- The page `docs/guide/install.md` is `/docs/guide/install`. The sidebar follows the folders.
- The logo and the favicon are `site/public/icon.svg`.
- Blume also writes a Markdown copy of each page and an `llms.txt` for agents. The text of `agents.llmsTxt.details` in [[site/blume.config.ts]] opens it, and says when to use `eths`.

`pnpm build` writes the site to `site/dist`, and [[site/vite.config.ts]] hands that folder to the plugin of Cloudflare. The file [[site/cloudflare.config.ts]] is the only config of the Worker.

## Deploys

The domain itself changes only with a release. A merge to `master` goes to `nightly.ethscriptions-rust.wgw.lol`, and a pull request that changes the site gets a preview of its own.

| Event | What runs |
| --- | --- |
| A pull request that changes `docs` or `site` opens or gets a push | [[.depot/workflows/preview.yml]] waits for the checks, deploys `pr-<number>.ethscriptions-rust.wgw.lol`, and writes the address in one comment. |
| Such a pull request closes or merges | The same job deletes the preview and marks the comment. |
| A normal merge to `master` | The job `nightly site` of [[.depot/workflows/release.yml]] deploys the preview `nightly`, which nothing deletes. |
| The merge of the release PR | The job `prod site` of the same workflow puts the new version on `ethscriptions-rust.wgw.lol`. |

The job of the preview waits in its first step, because `needs` cannot name a job of another workflow. It is not a job of `ci`, because a skipped job shows on every other pull request.

The delete checks out the default branch, because the branch of a closed pull request can be gone. A push and a close stop the run before them, so an older run cannot deploy the preview again after the delete.

The action `build-site` runs `pnpm build`, adds `/version.json`, and runs `cf build`. The variable `CLOUDFLARE_PREVIEW_BUILD` is `true` for a preview and for nightly, because `cf previews deploy` refuses a production build. With `--prebuilt`, the step that deploys uploads that output and builds nothing.

### version.json

Every deploy serves the static file `/version.json`, which names the commit that it shows. The script [[.depot/version.sh]] writes it into `dist` after `pnpm build`, with the header `Cache-Control: no-store`.

| Field | Value |
| --- | --- |
| `commit` | The full SHA. In a preview it is the head of the pull request, not the merge commit that CI checks out. |
| `source` | The tree of that commit on GitHub. |
| `channel` | `preview`, `nightly`, or `prod`. |
| `version` | The version that the push publishes. It is `null` in a preview, and on a nightly that publishes none. |
| `pr` | The number of the pull request in a preview, else `null`. |
| `built_at` | The time of the build, in UTC. |

After each deploy, the job reads the file from the public address for up to a minute. It fails when the file does not name the commit that it deployed. A local `pnpm build` writes no such file.

### Secrets

The jobs read two Depot CI secrets, `CLOUDFLARE_API_TOKEN` and `CLOUDFLARE_ACCOUNT_ID`. Only the step that deploys or deletes has them in its `env`.

Depot gives the token to the branch `master` and to the workflow `preview.yml`, and to nothing else. So it has two variants:

```sh
depot ci secrets set CLOUDFLARE_ACCOUNT_ID ethscriptions-rust --repo tunnckoCoreHQ/ethscriptions-rust
depot ci secrets set CLOUDFLARE_API_TOKEN ethscriptions-rust --repo tunnckoCoreHQ/ethscriptions-rust --branch master
depot ci secrets set CLOUDFLARE_API_TOKEN ethscriptions-rust-preview --repo tunnckoCoreHQ/ethscriptions-rust --workflow preview.yml
```

A pull request from a fork gets no secret, so its job builds the site and deploys nothing.
