# Research

Evidence behind how Mnemo teaches.

## Science of effective teaching and learning (December 2026)

[`science-of-effective-teaching-and-learning.md`](science-of-effective-teaching-and-learning.md)
answers one question: what is the most effective way to teach one person, and how do people
learn? It covers memory, instruction, practice, feedback, tutoring, AI tutors, motivation
and the neuroscience of learning, grades each practice by the strength of its evidence, and
ends with design rules for a one-to-one tutor. Its two tables (the five-move loop, and the
design decisions) are the quickest way in.

Read it before adding or changing a way Mnemo teaches. The gaps between its findings and
the app are listed as open items in [`TODO.md`](../../TODO.md) under Milestone 2.

## How the brain keeps what it learns (December 2026)

[`how-the-brain-keeps-what-it-learns.md`](how-the-brain-keeps-what-it-learns.md) adds to
the review above and does not repeat it. It asks what happens between meeting an idea and
using it months later: taking it in, keeping it, correcting it, using it somewhere new, and
steering one's own study. It found Mnemo strong on keeping and thin on re-using and
correcting, which led to **Use it somewhere new** (`mnemo_core::transfer`), the record of old
mix-ups (`mnemo_core::mixups`) and "two cases to compare" (`Approach::TwoCases`). It also
lists popular ideas the evidence does not support, so nobody builds them by mistake.

Two cautions. Most of its figures come from abstracts, and each citation says so. Remembering
*which* mistake a learner made is a sensible extension of the research on corrected errors,
not something a trial has tested.

Its notes are `encoding_and_attention.md`, `consolidation_and_timing.md`,
`errors_and_misconceptions.md` and `transfer_and_self_regulation.md` in [`notes/`](notes).

## Learning by conversation and pictures (December 2026)

[`learning-by-conversation-and-pictures.md`](learning-by-conversation-and-pictures.md) asks
how a tutor that talks and shows pictures should behave: turn length, pauses, interruptions,
captions, and when a visual helps or doesn't. It ends with ranked, testable rules and a "do
not build" list. Voice has not been shown to teach more than text.

### Limits of the first review

- Journal sites could not be opened when it was written, so almost every figure comes
  from an abstract or from someone else's summary. Each citation says which. A later pass
  compared the main figures with the papers' own abstracts in four open research databases
  (135 abstracts read) and with a few open full texts, and corrected the ones that
  differed. [`notes/abstract_check.md`](notes/abstract_check.md) lists what was confirmed,
  what was corrected and what could not be checked. Check a number against the paper
  before quoting it outside this project.
- Results from 2026 (the AI-tutor field trials in particular) are working papers and
  preprints that may change.
- No trial tests the whole recommended loop with a single learner; applying classroom and
  laboratory findings to a tutor is an inference.

### Notes

[`notes/`](notes) holds the research notes the report was written from, one file per area,
each finding with its source link. They are unedited working notes. A file ending
`_part2` or `_full` continues the file of the same name from a second pass;
`ai_tutors_2023_2026.md` is a provisional first version that `ai_tutors_2023_2026_full.md`
replaces. `abstract_check.md` was written last: it records the check of the report's
figures against the papers' own abstracts.
