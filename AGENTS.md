<!-- BEGIN orckales (template 1) -->

## Oracle tests

This repository tests its design with Orckales. An oracle captures the code's design as laws and enforces them against an independent model. Work oracle first, production second.

**Who owns what.** The laws belong to the people who maintain this repository: what the code promises, the authority for each promise, and its limits. Propose a law, but do not adopt or change one without their approval. The production code that the oracles own is yours. Whenever you change it, write the fast, small version, as an optimizing compiler for the oracle would. Anything that keeps every oracle passing is allowed, so a big refactor is fine when it makes the code better. The oracle is the review. Keep the change in proportion to the task. Improve the code that the work touches, and when you see a larger win elsewhere, offer it.

**How the work goes.**

- **Probe first.** Before you propose anything, call the real code with small programs and show what they print. Every law and every finding comes with a probe that can be rerun.
- **Propose the laws, then build only the approved ones.** Each law is a "For every ..." sentence with where its promise is written: the docs, a test, or a maintainer's decision. A question that nobody has decided is fine. State it as a limit.
- **Red first, like TDD, but the oracle goes red.** A bug becomes a law and a history that fail on the unchanged code. Then fix production at once, and show the run going green.
- **Never weaken or quarantine an oracle.** No `#[ignore]`, no `#[should_panic]`, no loosened expectation, no `#[mutants::skip]`, and no switch that turns a check off.
- **Build the strongest model the laws need.** Compare every observable result they speak about. The model states the rule a user relies on, never the code's algorithm, even when the docs describe that algorithm. Give each law a calibration: a wrong answer that the check must reject.
- **Run the properties with `cargo test`, then run the gap check.** A failure prints the law, the smallest counterexample, and a `replay:` line. The gap check can take minutes. Start it in the background with its output in a log at a path of its own, never a fixed path under `/tmp`, and read the new lines every few seconds. Act on a failing baseline first. Stop a run only by the process ID you recorded, never by name.
- **Green is not done.** A gap is a change to the owned code that no law notices. There are no equivalent mutants, so never call one equivalent. Widen the histories or the check until the oracle sees it, and keep going until a bug or a design question turns up.
- **Report classes of bugs.** Give the rule broken, and the measured share of generated inputs that break it. Never call one minor.

**Skills.** Each command prints a skill. Read what it prints in full, and follow it.

- To explore an area of the code or the whole repository, find where an oracle would help, or propose a new one: `cargo orckales skill explore`.
- Before you create or change an oracle, or change production code that an oracle owns: `cargo orckales skill design`.
- Before you review oracle work: `cargo orckales skill review`.
- Before you act on review findings: `cargo orckales skill evaluate-review`.
- Run `cargo orckales lint -p ethscriptions-sdk` after you edit an oracle file. Fix every report.
- Oracle files: `crates/ethscriptions-sdk/tests/*_oracle.rs`. Gap check: `cargo orckales gaps -p ethscriptions-sdk`.

<!-- END orckales -->
