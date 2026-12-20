# Changelog

## [1.1.1](https://github.com/dev-creations/auon/compare/v1.1.0...v1.1.1) (2026-12-20)


### Bug Fixes

* **security:** harden Workbench server, storage config, and UI sandbox ([9fbce53](https://github.com/dev-creations/auon/commit/9fbce53391b7a07408880667ba128621d1671e20))
* **security:** pass driver secrets via stdin and harden HTTP, browser, and parsers ([8b63121](https://github.com/dev-creations/auon/commit/8b6312149545eb691e29ae7f0089a85b6c37b198))

## [1.1.0](https://github.com/dev-creations/auon/compare/v1.0.0...v1.1.0) (2026-12-20)


### Features

* **analyzer:** add Go HTTP and Elixir Phoenix runtime plugins ([5e9184d](https://github.com/dev-creations/auon/commit/5e9184d2f682a04757709fbba2d7b66a7d6fcb23))
* **workbench:** redesign UI with clean light layout and progressive disclosure ([016a056](https://github.com/dev-creations/auon/commit/016a0567a65402cc37a41105c788e11aecbabac9))


### Bug Fixes

* **api:** force live_http transport for non-JS runtimes and pass API mode from UI ([32bd6c1](https://github.com/dev-creations/auon/commit/32bd6c191f2ec4006a01869e2e3d2e8ce9767727))
* **api:** read manifest.api_routes in single-call live_http detection ([14898be](https://github.com/dev-creations/auon/commit/14898be055d73a18500fe832e575787ab7b438a8))

## 1.0.0 (2026-12-17)


### Features

* **analyzer:** add OXC contract parser and modular runtime plugins ([48c5cb7](https://github.com/dev-creations/auon/commit/48c5cb714d0eef588b594e68cd503cb1bb196427))
* **browser:** add modular Playwright driver for Chromium, Firefox and WebKit ([f1af756](https://github.com/dev-creations/auon/commit/f1af75625a5b25c3a692f385dfdd3c90fe3bac6a))
* **core:** add Auon IR, formal model checker and driver protocol crates ([a07976e](https://github.com/dev-creations/auon/commit/a07976e6f2956ac727c0faf17138572019516d27))
* **engine:** add modular engine registry, SQLite history, AI logs, CI reports and CLI ([52016ce](https://github.com/dev-creations/auon/commit/52016ce0d79f6be1d1fc448a20474f7df44f96c6))
* **workbench:** add deterministic code-UI driver, auth plugins and TypeScript-checked UI ([dbffad1](https://github.com/dev-creations/auon/commit/dbffad14596863e92a6edfc6e7a7b11910dd0008))


### Code Refactoring

* **core:** translate Rust crates to English and remove legacy ve identifiers ([138a6ee](https://github.com/dev-creations/auon/commit/138a6ee3ab94b3cd0a3317672b95961323a3a4c8))
* **runtimes:** translate Workbench UI, drivers and playgrounds to English and rename ve identifiers ([d0c34d8](https://github.com/dev-creations/auon/commit/d0c34d8e9ae8b78ff531e9611d7d4f4e22ee1b19))


### Documentation

* add README, architecture guides, agent skill and playground examples ([6517af9](https://github.com/dev-creations/auon/commit/6517af90b2dc1f69248a75bc8114a16ebe9838af))
* rewrite README and translate docs and agent skill to English ([73bb248](https://github.com/dev-creations/auon/commit/73bb248061c95721d387d6aea7392ab1da3c3d06))
