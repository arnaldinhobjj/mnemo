---
name: adaptive-teaching
description: Required method for adding, changing or checking how Mnemo adapts its teaching when the learner doesn't understand — the teaching approaches (analogy, picture, steps, examples, story, song, abstract rule, hands-on, questions, contrast, two cases to compare, basics, or a new one), how Claude spots confusion and picks the next approach, the ```teaching block, the learner profile (~/Mnemo/Learner/learner.json), the one-click quick checks (```quiz blocks, quiz.rs) and how a wrong pick steers the next reply, the spaced review of answered checks (checks.rs, the review on the empty chat), teaching it back (the Feynman technique: feedback.rs, the ```feedback block and its card, the composer's teach-back mode), what the learner knows (mastery.rs: each concept's evidence, status and subject, the sidebar's You tab and its subject groups, the context sent to Claude), proof of learning (an idea lands in its lesson and becomes solid only on a right answer from memory on a later day), the hint ladder (Hint / Another hint / Show me) and Rule one out on a quick check, how sure the learner is (the Sure / Guessing pills on a quick check or review) and calibration (How well you judge), prerequisites (the teaching block's builds_on), Wrap up (free recall of a chat's ideas, recall.rs), Coming back (days with a review this week, rhythm.rs, first in the You tab), fill-in-the-blank and put-in-order checks (blank.rs, order.rs), memory cards (flash.rs, cards.rs: front and back, the ```cards block, the Cards panel, the Hint from the memory palace), the "I get it" / "Teach it back" / "Explain it another way" controls under a reply, and the card that offers Teach it back when an idea has just landed, the slash commands typed in the composer (slash.rs), Use it somewhere new (transfer.rs, the ```transfer block), the old mix-ups kept per idea (mixups.rs), and the questions asked before a lesson to find out what the learner already knows (diagnosis.rs, the ```diagnose block, the Before we start card, the teaching block's start). Use whenever a request adds or changes a way of explaining, changes how confusion is detected or how approaches are chosen, touches teaching.rs, the "Adapting to the learner" part of tutor.rs, chat::AnotherWay or App::learn_from_reply, or asks to make the teaching more personal or adaptive.
---

# Adaptive teaching

Teaching isn't done until the learner understands. When they are lost, Mnemo explains the
same idea a different *kind* of way, never repeats a way that failed on that concept, and
remembers across chats which ways work for this learner. The camshaft example below is
only an example: the method applies to every subject.

## Mandatory rules

1. **Claude decides, the app remembers.** Judging confusion and writing the explanation
   is Claude's job (the prompt). Counting what worked, and handing it back, is the app's
   job (`mnemo_core::teaching`). Don't move judgement into Rust heuristics.
2. **The system prompt stays stable** so it is cached: approach definitions and rules go
   in `tutor::system_prompt()`; anything that changes per chat or per learner goes in the
   context (`tutor::Context::teaching`, built by `teaching::context`).
3. **Every approach is a different kind, not a different wording.** A new approach must
   change how the idea is reached (senses, abstraction level, structure, who does the
   work), not just tone or length.
4. **Key, label and `how` together.** Each `Approach` has a `key` (snake_case, used in the
   block and stored in `learner.json`: never rename one, old profiles would lose it), a
   `label` that reads after "Explained" and "Explain it" ("as a song"), and a `how` that
   tells Claude concretely what to write. Add it to `Approach::ALL`.
5. **Learner choices are plain messages.** Chips and pickers send an ordinary learner
   message through `Message::ChatSuggest`, so the conversation shows what was asked and
   Claude reads it like typed text. No hidden instructions.
6. **Originality and safety in creative forms.** Songs, poems and stories are original.
   Songs may use a public-domain tune or a stated beat; never copy or parody a copyrighted
   song. No real people as characters unless the subject is history and it's accurate.
7. **Kind tone.** One short, warm line before switching ("Let's try it another way"), no
   apology, no blame, and a small question at the end to see if the new way landed.
8. **Checks test understanding, and wrong options are real misconceptions.** A quick
   check asks to predict, apply, compare or explain why; each wrong option is one
   mistake learners really make, with a `why` naming it, so a pick tells Claude what to
   fix. Alternate with open "explain it back" questions. Never reveal the right option
   before the pick.
9. **Understanding is not proof of learning.** Going right in a lesson only lands an
   idea. Solid and Mastered are earned by answers given without help when the idea had
   been out of sight for a day (`mastery::LATER`). Nothing answered under its own
   explanation, and nothing the learner merely says ("I get it"), may count as proof.
10. **Verify with the mock and headless** (see below) before saying a change works.

## Evidence to check first

`docs/research/science-of-effective-teaching-and-learning.md` reviews the research on
teaching and learning and grades each practice (retrieval, spacing, worked examples,
feedback, hints, ways of explaining, AI tutors). Before adding or changing a teaching
feature, find the practice in its two tables and build to the condition it names: for
example, retrieval and spacing are strongly supported, matching a preferred "learning
style" is not, and a learner's own sense of having understood is weak evidence beside a
later answer given without help. Say in the pull request which finding the change rests
on. Gaps already found are open items in `TODO.md` ("From the evidence review").

`docs/research/how-the-brain-keeps-what-it-learns.md` adds what the first review left out:
using an idea somewhere new, mistakes that come back, and popular ideas not to build.

## How it fits together

| Piece | Where | What it does |
|---|---|---|
| `Approach` (`ALL`, `key`, `from_key`, `label`, `how`, `Display`) | `crates/mnemo-core/src/teaching.rs` | The catalogue of ways to explain. |
| `parse_block` → `Note { concept, approach, learner: Signal, builds_on, subject }` | same | Reads the ```` ```teaching ```` block that ends every reply. `Signal`: `New`, `Confused`, `Partly`, `Understood` (how the learner's message this reply answers read). |
| `outcomes`, `tries`, `untried` | same | The outcome of reply *k* is the signal in note *k + 1* when it is about the same concept (case-insensitive). `untried` sorts the rest best-first for this learner. |
| `Learner` (`learn`, `score`, `load`, `save`) | same | Tally per approach across chats in `~/Mnemo/Learner/learner.json`; `score` starts neutral (0.5) so one try doesn't decide. |
| `subject_name`, `Concept::subject`, `set_subject`, `subject_of`, `by_subject`, `subjects` | `teaching.rs`, `mastery.rs`, `sidebar.rs` | Subjects: the teaching block's optional `subject`, tidied and kept per idea; the You tab groups ideas by it (foldable blocks with "N of M solid" and a status bar) once two or more are named, and Claude is told the subjects so far. |
| `builds_on`, `set_builds_on`, `foundations`, `needed_by`, `foundations_context` | `teaching.rs`, `mastery.rs` | Prerequisites: the teaching block names up to four ideas this one rests on; they are kept per concept, shown in the You tab, told to Claude when weak (check the weakest first when stuck), and put first on the pick-up card. |
| `recall::{message, read, parse_block}`, `recall_card`, `record_recall` | `crates/mnemo-core/src/recall.rs`, `chat.rs`, `main.rs` | **Wrap up**: free recall of every idea in the chat. The request is a headed message ("Wrap up · N ideas"); Claude asks without explaining, then grades with a ```` ```recall ```` block; each idea becomes `Evidence::Recall` (signed like a teach-back, not counted towards mastered). |
| `blank::{parse_block, Blank::{grade, hint, hinted}, typed, HINT_SUFFIX}`, `blank_card`, `record_blank` | `crates/mnemo-core/src/blank.rs`, `chat.rs`, `main.rs` | **Fill in the blank**: the learner types the missing word (recall, not recognition). Graded in the app (case, punctuation, articles, numbers by value, small typos forgiven); "I don't know yet" is honest, not wrong. **Hint** shows the first letter and length. Recorded as a check for the concept. |
| `order::{parse_block, Order::{shuffled, read, is_right, mix_up, hinted}, HINT_SUFFIX}`, `order_card`, `record_order` | `crates/mnemo-core/src/order.rs`, `chat.rs`, `main.rs` | **Put in order**: the learner taps shuffled steps into order (how the parts of an idea connect). Each step is marked in or out of place; Claude is told the first swapped pair to explain. **Hint** places the first step. Recorded as a check and kept for reviews (`Check::Order`). |
| `steps::{parse_problem, parse_marking, message, read, fix_text, Outcome}`, `problem_card`, `marking_card`, `App::{steps_for, record_steps}` | `crates/mnemo-core/src/steps.rs`, `chat.rs`, `main.rs` | **Step check**: Claude sets a ```` ```problem ````; the learner writes their own steps (composer steps mode, one per line, sent as "My steps · concept"); Claude's ```` ```stepcheck ```` block marks the first wrong step with why and a cue, leaving later steps unmarked. Recorded as a check on the first marking and on a solve after fixes (`helped`). Rests on step-level feedback (0.76 against 0.31). Not in reviews: marking needs Claude, and reviews must stay free. |
| `checks::{HARD_AFTER, LAPSE_GAP, HARD, Deck::{hard, rescue}, Card::{is_hard, lapses}}`, `rescue_message`, `App::rescue`, `hard_note`, `rescue_button` | `crates/mnemo-core/src/checks.rs`, `main.rs`, `chat.rs` | **Hard-card rescue**: a check or card missed on `HARD_AFTER` (4) different days (misses within `LAPSE_GAP` count once, so tries again in one review don't add up) leaves reviews as hard. The review says so and offers **Teach it another way**, as do the new-chat review invite and the check's line in its lesson. That asks Claude for the idea again with a different approach and a fresh check (prompt rule "I keep missing this in my reviews"); the card goes back in reviews from the bottom of the ladder a day later. Never show a hard card again unchanged. |
| `stats::{deck, days, DeckStats}`, `sidebar::stats_section` | `crates/mnemo-core/src/stats.rs`, `sidebar.rs` | **Review stats** (You tab, **Reviews**): the share of answers remembered (totals per card, so lesson answers count too), cards in reviews and settled (3 right in a row), due this week, a 30-day forecast of reviews due and a four-week calendar of days with a review (the same times as Coming back). Nothing new is stored. No points or streak pressure: the note frames the numbers as how spacing works. |
| `stats::{week, WeekRecap}`, `Concept::proved_since`, `sidebar::week_section` | `crates/mnemo-core/src/stats.rs`, `mastery.rs`, `sidebar.rs` | **Weekly recap** (You tab, **This week**, first section): ideas first taught in the last 7 days, ideas solid or mastered now and proved this week, reviews and their days, sittings (moments of study grouped [`SITTING_GAP`] apart: no minutes, since nothing times study) and reviews due over the next 7 days. Nothing new is stored. |
| `slash::STUDY_GUIDE`, `App::keep_study_guide` | `crates/mnemo-app/src/slash.rs`, `main.rs`, `tutor.rs` | **Study guide** (`/guide`, or **Study guide** on the lesson summary): the tutor writes Glossary, Key ideas, Questions and Answers from what the chat taught (no teaching block, no checks), and the reply is saved to `notes/study-guide-<chat title>.md` with a line under it saying where. Short-answer questions ask for recall, not recognition. |
| `plan::{Plan, lay_out, request, parse_block}`, `Deck::peak_by`, `App::keep_plan`, `sidebar::plan_section`, `chat::plan_card` | `crates/mnemo-core/src/plan.rs`, `checks.rs`, `main.rs`, `sidebar.rs`, `chat.rs`, `tutor.rs` | **Study plan with a goal date** (You tab, first section): the learner names a goal and a day; the reply's `plan` block lists the lessons, laid out evenly over the first four fifths of the days (the rest for reviews only). One plan at a time (`plan.json`). With a plan, every review due after the eve of the goal day is pulled in to that eve whenever the deck is saved, so reviews peak when needed. Lessons are marked done by hand; **Start** opens the next in a new chat. |
| `sources::{load, context, add, RULE}`, `chat::sources_toggle`, `App::add_source` | `crates/mnemo-core/src/sources.rs`, `main.rs`, `chat.rs` | **Teach from my sources**: the files in the project's `sources/` (PDF pages, or numbered sections of Markdown, text, CSV and saved HTML) go in the context while the **Sources N** pill is on, with the rule to teach from them first and cite `[file, p. N]` / `[file, § N]`, and to say when they don't cover the question. Capped at `MAX_CHARS`; a file dropped on the window is copied in. Check it with `cargo run -p mnemo-core --example read_sources -- <project>`. |
| `Deck::{siblings, available, even_out}`, `checks::{SIBLING_REST, CATCH_UP_AT}` | `crates/mnemo-core/src/checks.rs`, `chat.rs` | **Siblings and an even load**: a card waits 16 h after a sibling (a quick check on the same idea, or a cloze card from the same sentence) was answered right, and one cloze card of a sentence per review; missed siblings still return together. A memory card's back gives away a quick check on the same idea, so in a review the check comes first and after a card, however it was marked, the check waits 16 h. Waits of a week or more move up to a tenth either way to the quietest day. Every count of what is due goes through `available`, so the invite, the badge and the review agree. From `CATCH_UP_AT` due the invite says it's a pile from time away. |
| `rhythm::{streak, streak_words, REST_DAYS}`, `Reminders::streak` | `crates/mnemo-core/src/rhythm.rs`, `reminders.rs`, `sidebar.rs` | **Gentle streak** (off by default, **Streak** under Coming back): study days (lessons or reviews) in the current run; up to `REST_DAYS` days in a row without study never break it. Never use it to nag or to reward volume. |
| `Reminders::{goal, hour, TIMES, time_label}`, `rhythm::summary_for`, `sidebar::goal_controls`, `local_hour` | `crates/mnemo-core/src/reminders.rs`, `rhythm.rs`, `sidebar.rs`, `main.rs` | **Weekly practice goal** (Coming back): days a week with a review (1 to 7, three suggested, kept in `reminders.json`) and the time of day reminders may go out from (local time via `chrono`). Below three, a faint line says three is what works. Goals count days with a real review, never points or time in the app. |
| `Concepts::{hit_rate, hit_rate_context}`, `mastery::AIM_RIGHT` | `crates/mnemo-core/src/mastery.rs`, `tutor.rs` | **Checks pitched at about 85% right**: the last `AIM_WINDOW` (20) quick checks, right without a hint, told to Claude once there are `AIM_MIN` (8), with whether that is below, near or above the aim. The prompt decides the pitch (a smaller step closer to the example, or a new case with fewer cues) and never tells the learner the percentage. |
| `Review::grown`, `chat::{grown_words, done_words}`, `Deck::next_due` | `main.rs` (`record_concept`), `chat.rs`, `checks.rs` | **A review with a clear end**: the finished card names ideas the review made solid or mastered (informational praise for proof from memory, never points for showing up) and says whether that was everything due (palace objects too) and when the next review comes. |
| `chat::lesson_summary`, `stats::due_words` | `chat.rs`, `crates/mnemo-core/src/stats.rs` | **End-of-lesson summary**: after a Wrap up's grading (the last reply holding a `recall` block), one card lists the chat's ideas (taught and graded) with their status now, how many checks and cards on them are in reviews and when the first comes back, and one button: **Review now** when anything is due, else **Start a new lesson**. It reads stored state only; it never grades. |
| `tutor::GUIDE_ME`, `App::guide_me`, `chat::guide_toggle` | `tutor.rs`, `main.rs`, `chat.rs` | **Guide me** (composer pill, any time in a chat): while on, the context tells Claude to answer only with questions and hints until the learner has tried, then feedback on the try and the next hint; the full answer after two tries or when asked for. Activity logs each switch. |
| `flash::{cloze, GAP}`, `cards::form` | `crates/mnemo-core/src/flash.rs`, `cards.rs`, `main.rs` | **Cloze cards**: in the card form, a sentence with [bracketed] phrases and no back makes one memory card per phrase, its front the sentence with that phrase as […]. They are ordinary memory cards after that (the learner's own, in the pack chosen). |
| `practice::{pick, close, message, read}`, `Concepts::related`, `practice_invite`, `practising` | `crates/mnemo-core/src/practice.rs`, `mastery.rs`, `chat.rs` | **Mixed practice** (interleaving): up to three ideas rested an hour or more: the weakest, then ideas easily confused with it (same subject, one building on the other, or a shared foundation) from other lessons, then any from other lessons. When all are related the request asks for questions where telling them apart is the hard part. Claude asks one quick check at a time without naming the idea; the teaching line stays hidden until the check is answered. |
| `transfer::{ready, message, read, context, parse_block, Use, Graded}`, `Concepts::record_use`, `chat::{open_situation, transfer_card, situation_invite}`, `App::record_transfer` | `crates/mnemo-core/src/transfer.rs`, `chat.rs`, `main.rs`, `slash.rs` | **Use it somewhere new** (empty chat, or `/apply`): a problem from a situation the idea hasn't been met in, without naming the idea; the reply's ```` ```transfer ```` block grades it and says what both situations share. Up to `PLACES` (3) situations per solid idea. |
| `mixups::{Mixup, KEEP}`, `Concepts::{mixed_up, put_right, mixups_context}`, `Concept::held_mixups`, `Review::hunch` | `crates/mnemo-core/src/mixups.rs`, `main.rs`, `chat.rs`, `sidebar.rs` | **Old mix-ups**: the wrong option picked, kept on its idea. One held with confidence, or on two occasions, is named by the review when it returns or is beaten, listed in the idea's history and told to Claude. |
| `mastery::{Way, WayResult}`, `Concepts::{record_way, ways_context}`, `Concept::{landed_way, missed_ways}` | `crates/mnemo-core/src/mastery.rs`, `main.rs`, `sidebar.rs` | **What worked on each idea**: every try's outcome is also kept on its concept across chats (the last 12). Claude is told which way made the idea land and which didn't, for the idea being taught or the one a refresher goes back to; the You tab shows "Landed as a song". |
| `flash::{Flash, Place, Hint, Set, parse_block}`, `Check::Flash`, `Deck::{add_card, edit_card, remove_card, flash_cards, due_kinds}`, `cards::{panel, face, reply_card}`, `App::keep_cards` | `crates/mnemo-core/src/flash.rs`, `checks.rs`, `crates/mnemo-app/src/cards.rs`, `main.rs` | **Memory cards**: front and back, written by the learner in the **Cards** panel or by Claude in a ```` ```cards ```` block. They sit in the review deck with the quick checks. A review shows the front, **Hint** (the palace object's house and picture, or the card's own words), **Show answer**, then the learner's own mark. |
| `store::load_json` | `crates/mnemo-core/src/store.rs` | How every learner file loads: an unreadable one is copied to `name.unreadable-<seconds>.json` before starting empty, so a save can't wipe the learner's history; `store::take_unreadable` names them, and the empty chat and Activity tell the learner. New learner files must load through it. |
| `context(notes, learner)` | same | The "Teaching so far…" text: tries on the latest concept with outcomes, untried ones best-first, a nudge after two misses, and the learner's overall tally. |
| "Adapting to the learner" section | `crates/mnemo-app/src/tutor.rs` | Signs of being lost or of understanding, the switching rules, the approach list (`approaches()` from `how`), the block format. |
| `teaching_notes`, `teaching_note`, `ReplyBlock::Teaching`, `teaching_line` | `crates/mnemo-app/src/chat.rs` | Reads notes from finished replies; shows "💡 Explained as a song · concept". |
| `AnotherWay` (`Any`, `Way`, `Worked`), `another_ways`, `another_way`, `GOT_IT` | same | **I get it** chip and **Explain it another way ▾** picker under the latest finished reply. Its order comes from `teaching::untried_with` and `Concepts::past`: the way that made this idea land before first ("· worked before"), ways that didn't land on it last. |
| `keep_quote_lines` | same | Hard breaks between blockquote lines so lyrics and poems keep their lines. |
| `Quiz`, `parse_block`, `answer_message`, `chosen` | `crates/mnemo-core/src/quiz.rs` | Quick checks: 2 to 5 distinct options, one right, a `why` each; the pick is the learner's next message ("My answer: “…”"). |
| `rule_out`, `ruled_out`, `answer_message_full` | `crates/mnemo-core/src/quiz.rs` | **Rule one out** on an open check: strikes a random wrong option (never below two left) and shows its why; the answer says "· N ruled out" and is recorded with `helped: true`, which counts for nothing towards solid. |
| `rhythm::{review_times, week, summary, TARGET}`, `sidebar::rhythm_section` | `crates/mnemo-core/src/rhythm.rs`, `sidebar.rs` | **Coming back**, first in the You tab: the last 7 days (24-hour windows), filled on days with a review: a quick check or recall on an idea out of sight for an hour or more, or a palace walk. Derived from stored evidence; it counts days with a review, never lessons read, and aims for 3 a week. |
| `Calibration`, `Concepts::calibration` | `crates/mnemo-core/src/mastery.rs` | How often the learner is right when sure and when guessing (lessons and reviews); advice after `CALIBRATION_MIN` answers in a group, shown in the You tab and told to Claude. |
| `Sure`, `confidence`, `answer_message_with` | `crates/mnemo-core/src/quiz.rs` | How sure the learner was (the optional **Sure** / **Guessing** pills on an open check): the pick ends "· I'm sure" / "· just guessing"; `chosen` ignores it. `ask()` turns it into the quiz note (confident error, lucky guess) and `Evidence::Check { guessed }`. |
| `ReplyBlock::Quiz`, `quiz_card`, `quiz_of` | `crates/mnemo-app/src/chat.rs` | The card: buttons while open (latest finished reply only), then the pick red/green with why and the right one green; "Not answered" when the chat moved on. |
| Quiz note in `App::ask` | `crates/mnemo-app/src/main.rs` | Logs "Quick check: right / not yet" and puts "The learner just answered … right / not right (that option shows …)" first in the teaching context. |
| `feedback::{message, read, parse_block}`, `Feedback`, `Level` | `crates/mnemo-core/src/feedback.rs` | Teaching it back: the learner's explanation is a plain message headed "Teaching it back · concept"; Claude answers with a ```` ```feedback ```` block (level, `right`, `missing`, `mixed_up`). |
| `App::teach_back`, `TeachBack`, `feedback_card`, `App::record_feedback` | `main.rs`, `chat.rs` | The **Teach it back** chip puts the composer in teach-back mode (banner with ×, "Explain “…” in your own words" placeholder); sending wraps the text; the reply's block becomes a card (level badge, You got / Missing / Mixed up); Activity logs "Taught back “c”: level". |
| `App::learn_from_reply`, `learner_dir` | `crates/mnemo-app/src/main.rs` | When a reply ends: updates and saves the profile, logs "Explaining … another way" / "… landed …" in Activity. |
| `mastery::{Concepts, Concept, Evidence, Status}` | `crates/mnemo-core/src/mastery.rs` | What the learner knows across chats (`Learner/concepts.json`): evidence per concept (teaching signals, quick checks in lessons and reviews, teach-back levels; the last 24) and a status from it: Learning, Shaky, Landed (it went right in its lesson), Solid (one proof: right without help after `LATER` = 20 h out of sight), Mastered (`MASTERY_PROOFS` = 3 proofs in a row and a solid teach-back), plus *fading* for solid ones unseen for 21 days. `context(now)` lists the 12 most recent by status for Claude, marking landed ones "ready to check" once they have rested. |
| `Concept::{shown, proofs, ready, status_words, next_step}`, `Seen::rested`, `Concepts::explained`, `Evidence::{passes, recalled}` | `mastery.rs` | **Proof of learning.** `shown` is when the idea was last in front of the learner (an explanation, or a marked answer); each piece of evidence keeps how long it had rested. `proofs()` counts passes after a rest since the last miss. `next_step` says in the learner's words what would move the idea up. |
| `chat::{asks_only, own_words, recalled_for}`, `App::check_in_sight` | `chat.rs`, `main.rs` | Which answers come from memory. A reply to a refresher, a wrap-up or a mixed-practice request only asks; any other reply explains, and `learn_from_reply` then calls `Concepts::explained`. A check under an explaining reply is marked in sight before it is counted. An answer in the learner's own words to a refresher's question is recorded as `Evidence::Recall` from the reply's signal. |
| `Concepts::to_revisit_but`, `Revisit`, `refresher_message`, `read_refresher` | `mastery.rs` | Ideas to go back to (shaky; unproven, that is landed and rested with no check waiting in the deck (`Deck::covers`), offered as **Lock in**; fading; unfinished; not seen for `REVISIT_AFTER` = 12 h) and the learner's "Refresher · concept" message; `chat::pick_up` shows up to three on the empty chat, and `App::ask` marks a refreshed idea as seen. The prompt's "Coming back to an idea" asks Claude to make them recall it before explaining. |
| `HINTS`, `hint_step`, the hint chip in `another_way`, `attempt_message`, `CANT_START`, `App::attempting` | `chat.rs`, `main.rs` | The hint ladder: **Hint**, **Another hint**, **Show me**, each an ordinary message (**Show me** first puts the composer in attempt mode: the learner's try is sent with the request for the steps, or **I can't start**); the step is the number of hint requests since the learner's last other message; hidden while a quick check is open, after "Show me" and under a reply that graded an answer and asks nothing more (`graded_last`; a hint there would count against an idea just shown to be known). The prompt's "Hints" section says what each step may give away. |
| `App::record_concept`, the You tab | `main.rs`, `sidebar.rs` | Records evidence from `learn_from_reply` (not for a teach-back reply, counted from its feedback), quiz answers, review picks and `record_feedback`; logs "“c” landed" or "“c” is now solid/shaky/mastered" when the status changes, with what would move it up next. The **You** tab lists concepts by status (a row reopens its lesson) and **How you learn best** (approach tallies with bars, **Start over** with a confirm). |
| `diagnosis::{parse_block, Diagnosis::{answer_message, read, right, note}, Pick, Start, applies, context, HEADING, SKIP}`, `chat::{diagnosis_of, diagnose_card}`, `App::record_diagnosis`, `Note::start` | `crates/mnemo-core/src/diagnosis.rs`, `chat.rs`, `main.rs`, `teaching.rs` | **Before a lesson**: when a chat opens at Working depth or deeper, the app tells Claude so and which subjects have ideas; for a new subject Claude replies with a ```` ```diagnose ```` block (one or two questions in the quick-check shape) and no teaching. The **Before we start** card takes a pick or **I don't know yet** per question (changeable until **Start the lesson**; **Skip** beside it); the answers are one plain message, marked at once on the card. Claude is told how each went and pitches the lesson, naming the pitch in the teaching block's `start` (`basics`, `gaps`, `ahead`), shown on the teaching line and in Activity. |
| `matching::{Round, Side, Outcome}`, `cards::match_board`, `Message::MatchStart` | `crates/mnemo-core/src/matching.rs`, `cards.rs` | **Quick match**, a timed warm-up pairing memory cards' fronts and backs (due ones first, at most 6, no two cloze siblings). Matching is recognition, not recall, so a round never moves a card's review date and only logs its time in Activity. Keep it that way: reviews come from recalling. |
| `fsrs::{Schedule, Memory, Tally}`, `Deck::{schedule, fsrs}`, `Card::memory`, `Message::Schedule` | `crates/mnemo-core/src/fsrs.rs`, `checks.rs`, `sidebar.rs` (Review schedule) | **FSRS option** beside the fixed gaps (still the default). Every answer updates the card's FSRS memory whichever schedule is on, and every real review (a day or more after the last answer) scores FSRS's prediction in `Tally` before the answer is known, so the You tab can show how well it predicts this learner. A miss still comes back in `RETRY_AFTER` under either schedule; hard cards and `even_out` work the same. Don't make FSRS the default without that measure. |
| `plan::ReadyCheck`, `Plan::{pass, ready_request}`, `App::record_ready`, `Message::PlanReady` | `crates/mnemo-core/src/plan.rs`, `main.rs`, `sidebar.rs` | **Ready to move on?** on the study plan's next lesson: 3 quick checks in one chat, one per reply, no teaching first; only unaided right answers (no hint, not a guess) count, and 3 of 3 ticks the lesson. Leaving the chat drops the check. |
| `roleplay::{Roleplay, request, read_request, is_end, END, EXAMPLES}`, `App::{roleplay, roleplay_setup}`, `Message::Roleplay*`, `chat::roleplay_setup` | `crates/mnemo-core/src/roleplay.rs`, `main.rs`, `chat.rs`, `slash.rs` | **Roleplay** (`/roleplay`): Mnemo plays a character the learner names, in short turns, correcting nothing during the scene; **End and get notes** sends `END` and the next reply steps out with what went well and at most three fixes quoting the learner. `ask` reads the start and the end from the learner's message (rule 5); the reply after the notes ends it. History figures are played true to the record (rule 6). |
| `plan::Placement`, `Plan::{can_place, place, placement_request}`, `App::record_placement`, `Message::PlanPlace` | `crates/mnemo-core/src/plan.rs`, `main.rs`, `sidebar.rs` | **Course placement** (**Find where to start**, only before any plan lesson is done): one quick check per lesson, in order, no teaching; a right answer without help skips the lesson (`Step::placed`, "Known already"), two misses in a row end it, and the rest are spread again from today. Like the Before we start card, the answers are not evidence and never enter the deck (`record_quiz` returns before `keep_quiz`). |
| `Card::asked`, `checks::{typed_form, recall_form, TYPE_FROM, RECALL_FROM, TYPED_GAP}` | `crates/mnemo-core/src/checks.rs`, `chat.rs` (`review_card`, `blank_title`) | **Harder forms as an idea gets stronger**: a choice check right `TYPE_FROM` (2) times in a row is asked with the answer typed (short answers only), and `RECALL_FROM` (4) times in a row as free recall, the learner turning and marking it. Marking goes through the check shown (`Review::check`), so a new form needs no new marking path. |
| Mock replies | `scripts/mock_claude.py` (`chat_reply`, `TEACH`) | Lesson tagged `analogy`; "don't get it" / "another way" → a song tagged `confused`; "get it now" → a check tagged `understood`; "Teaching it back" → a `partial` feedback block and a picture fixing the mix-up, tagged `partly`; an answer typed after a "Refresher · " question → `understood` when it contains "300", else `partly`. |

## Adding a new approach, step by step

1. **Check it is a new kind** (rule 3). Write one sentence on how it reaches the idea
   differently from every existing approach. If it is a variant, improve that approach's
   `how` instead.
2. **Add the variant** to `Approach`, `ALL`, `key`, `label` and `how` in `teaching.rs`.
   Write `how` as instructions Claude can follow: form, length, structure, and how to end
   (a question that tests whether it landed). Mention which app features it can use
   (teaching animations, the 3D model and its parts, the memory palace).
3. **If it needs rendering help** (like `keep_quote_lines` for songs), add it in
   `chat.rs` before Markdown is parsed, with a unit test. If it needs a new block type,
   follow the `split_fence` pattern and the `chat-teaching-animations` skill.
4. **Tests:** the `from_key`/`key` round trip covers new variants automatically; add a
   prompt assertion in `tutor.rs` tests if the prompt mentions it specially.
5. **Mock:** if the headless check needs it, add a phrase to `chat_reply` in the mock that
   returns a reply using it, tagged with its key.
6. **Docs:** README (the list of ways), PLAN §5.2, TODO, AGENTS.md (API line).

## Changing how confusion is detected or approaches are chosen

- Signs of being lost or understanding: edit the prompt's "Adapting to the learner"
  bullets. Keep them observable in the learner's text.
- Per-learner ranking: `Learner::score` and `untried`. Keep the neutral start; test with
  `learns_what_works_for_this_learner`.
- What Claude is told each time: `teaching::context`. Keep it short (it is sent on every
  request) and keep the exact phrases the tests check, or update the tests.
- Thresholds (e.g. "after two misses, check the basics or offer a choice") live in both the
  prompt and `context`; change them together.

## After watching

- An animation or video card on the latest reply with no check of its own offers **Try a
  question on it** (`chat::attempt_after_watching`, `attempt_row`): it sends
  `slash::check_request("quiz", concept)`, the same as `/quiz`. Don't add a second
  attempt button where the reply already has a check.
- Storyboards carry the idea only: no decorative scenes, and each scene cues the part that
  matters. Keep that rule when changing the video prompt.
- **On a call** (`tutor::SPOKEN`) the reply opens with a sentence or two, then the picture,
  then a sentence for each beat, so the learner never waits in silence for a drawing. A
  video is only ordered there (a `video` block with an `order:` line; `call.rs`): never have
  the tutor write one in a spoken reply, because it would hold up the conversation.

## Choosing a way of explaining

- The kind of content decides first (process → steps or animation, structure → picture,
  abstract concept → examples and a contrast, procedure → worked example); the learner's
  tally (`Learner::approaches`, the You tab's **What has worked so far**) only breaks ties.
  Never word it as a learning style: there is no adequate evidence for matching teaching
  to one. When switching, the reply maps the new form onto the old one.

## Checking the checks

- Every new deck card (and each other version of a quiz) is answered by Claude without
  its key (`verify::request`, then `verify::agrees`); `App::verify_new` runs after
  `Deck::add` grows the deck, `App::poll_verdicts` on `MarkTick`. Ordering checks are
  not checked. Compare blanks with `Blank::grade`, never with string equality.
- A card with `flagged` set is out of reviews everywhere: go through
  `Card::asked_in_reviews` (`due`, `due_count`, `due_later`, `covers` already do).
  **Report a mistake** (`Message::ReportCheck`, `chat::report_line`) sits on every answered
  check card; in a review use `Review::drop_card`, which keeps the count right.

## Lesson shape and faded examples

- Small steps with a question each, and fading (worked example → **Complete the solution**
  → whole problem), are asked for in the system prompt; the app does not enforce them.
- A ```` ```complete ```` block is a `Blank` with `task`, `before` and `after` set
  (`blank::parse_complete`, `Blank::is_complete`). Reuse the blank paths for it (grading,
  hints, `record_blank`, the deck, reviews) and draw it through `chat::worked_steps`, so the
  lesson card and the review card show the same numbered steps. A step shown after the gap
  must not give its answer away.

## Changing quick checks

- Answered checks are kept in `mnemo_core::checks::Deck` and asked again on the palace's
  ladder; reviews run without AI from the card's options and whys, with the options
  shuffled. Keep that free: a review must never start a request on its own (only **Ask
  Mnemo about it**, which the learner presses, sends a message).
- Due checks are shown in three places that must agree (`Deck::due_count`): the empty
  chat's `review_invite`, the badge on the Chats button and the top of Past chats. The
  review reminder counts them with the palace's objects (`Reminders::message`), and the
  minute tick runs while `Deck::due_later` is true. Close a review only through
  `App::leave_review`, so one left part-way is logged in Activity.
- A missed check is asked again at the end of the same review until it is right once
  (`Review::count`, at most `Review::MAX_ASKS` asks): successive relearning. Second tries
  (`Review::retry`) stay out of the score and the calibration row (`Review::relearnt`),
  and are never proof of learning: the answer was on screen a minute before. Leave the
  deck's `record` as it is, so a review closed early still retries in an hour.
- A quiz may carry `variants` (other questions on the same idea, written with the lesson,
  at most `quiz::MAX_VARIANTS`). Reviews ask through `Card::asked`, never `card.check`
  directly: the question itself until it has gone right once, then each version in turn
  (`Quiz::fresh`). Mark and explain from the version shown (`Review::check`), and keep
  the card matched by the question itself, so `variants` never make a second card.
- A review takes the most overdue checks, then interleaves their ideas (`Deck::due`):
  never two on the same idea in a row while another is left, so no answer comes from
  the check just before it. Keep the selection by overdue and the mixing separate: the
  limit must still pick the cards that need it most.
- Keyboard answers go through `App::answer_key`, which sends the same messages as the
  buttons (`ReviewPick`, `ReviewNext`, `ReviewEnd`, or the lesson pick's `ChatSuggest`), so
  keys and clicks are recorded alike. `App::answer_target` says what is open and
  `App::live_answer_keys` which keys would act; the composer takes only those (letters
  never: a message may start with one). A new kind of check that wants keys adds them
  there, not in a second listener.
- Slash commands (`slash.rs`) are another way in to the same actions, never new ones:
  each runs exactly the message its button sends. A new control under a reply or on the
  empty chat gets a command in `slash::all`, with a reason in the learner's words for
  when it can't run (it stays listed, greyed) and the same conditions as its button.
  Keep `matches` pure over `Ctx` and add a test case for the new command.

- What makes a good check lives in the prompt (`tutor.rs`, the bullets after "End a
  lesson"); the example block there must parse (a test checks it).
- New kinds (ordering, fill in the blank) get their own field in the block and their own
  card; keep the answer as a plain learner message that `chosen` (or its equivalent) can
  read back, so nothing needs a separate store.
- What Claude is told after a pick is built in `App::record_quiz`; keep it factual (right
  or not, the misconception, the right answer).
- Every kind of check offers **I don't know yet** (`quiz::DONT_KNOW`, `blank::DONT_KNOW`).
  It is an honest gap, not a wrong answer: Claude teaches the idea as new, a different
  way, never "corrects" it; it counts as a miss in the deck and in the evidence, and
  carries no sure / guessing, so calibration ignores it. Keep it one calm click, never
  hidden behind a confirmation.

## Changing the questions before a lesson

Rests on the evidence review's "Diagnose first": prior knowledge decides which method
works (more help suits a beginner, less help suits someone who knows the basics), an
attempt before the explanation helps when the answer follows promptly, and when the
level is unknown too much guidance costs less than too little.

- The app states facts, Claude decides (rule 1). `diagnosis::applies` and `context` only
  say that a deeper lesson opens a chat and which subjects have ideas; whether the message
  starts a lesson on a new subject, what to ask and how to pitch from the answers all live
  in the prompt's "Before a lesson" section. Never grade a level in Rust: the card's
  "1 of 2 known already" is a count, not a judgement.
- The asking reply teaches nothing: no explanation, no teaching block. `chat::teaching_note`
  returns none for a reply with a `diagnose` block even if Claude wrote one, so no concept
  is recorded, no way of explaining is tallied and no chips show under it.
- These answers are not evidence and are not kept for reviews: nothing was taught yet, so a
  miss is not a mistake and must never make an idea shaky or enter the deck. Do not route
  them through `record_quiz` or `Concepts::record`.
- **I don't know yet** and **Skip** stay calm, first-class answers: one click, no
  confirmation. A skipped or unanswered card means the level is unknown, which is taught
  like a beginner (`basics`).
- The answer follows the attempt at once: the card marks every question as soon as the
  answers are sent (through `quiz_options`, like a quick check), and the lesson follows.
- Keep it short: at most `diagnosis::MAX_QUESTIONS` (2), only on a chat's first message,
  only at Working depth or deeper, and never when the subject already has ideas (the
  statuses in the context then say what the learner knows).
- The answers are a plain learner message (rule 5): `HEADING` then a numbered line per
  question, read back by `Diagnosis::read`; `SKIP` is matched exactly. Both are matched in
  the mock and quoted in the prompt; change them together. `Start` keys are stored in
  saved chats: never rename one.
- Check it headless with the mock at Working depth (the headless skill's "Before a
  lesson"): the three pitches, skip, a restart, and that a second lesson on the same
  subject and an Overview lesson start at once.

## Changing what the learner knows

- Statuses come only from recorded evidence (rule 1): never infer understanding in Rust
  from the learner's text. New kinds of evidence get an `Evidence` variant (serde tag
  `kind`; never rename a stored one) and a `sign` (+1, 0, −1).
- Keep `Concepts::context` short (12 concepts) and in the per-request context, never in
  the system prompt. Concept names are matched without case or extra spaces, so the
  prompt asks Claude to reuse exact names.
- Subjects (`Concept::subject`) only group ideas for the learner; they never change a
  status. Tidy every name through `teaching::subject_name` so "maths" and "Mathematics"
  land in one group, and keep the "Subjects so far" line in `Concepts::context` so Claude
  reuses names. Older ideas without one borrow a subject from the same chat
  (`subject_of`), never from their name. The You tab only groups by subject once two or
  more are named; with one, the status lists are clearer.
- A status change is worth an Activity line; ordinary evidence is not: it goes in the
  idea's history in the You tab (`Concept::history`). A new kind of evidence needs a
  line there too, in the learner's words, with the same sign as `Evidence::sign`.
- Refreshers start with retrieval, never with re-explaining; keep that in the prompt.
  Messages with a heading line ("Refresher · ", "Teaching it back · ", "Wrap up · ",
  "Mixed practice · ") are titled by that line; a new kind of headed message goes in
  `mnemo_core::chat::headed`, which `Conversation::title`, `ask()` and the bubble use.

## Changing what counts as learnt (proof of learning)

Rests on the evidence review's finding that learners misjudge their own learning and that
a delayed test taken without help is the only proof of it.

- Three things must all hold for a proof: the evidence `passes()` (right, no hint, not a
  guess; a solid teach-back or recall), the idea had been out of sight for `LATER`, and
  the answer was marked by the app or graded by Claude from memory. `Evidence::Taught`
  never passes, whatever the signal.
- Anything that puts an idea on screen must count as showing it. A new kind of reply
  that explains needs nothing (`learn_from_reply` calls `Concepts::explained` unless
  `chat::asks_only`); a new kind of reply that only asks (like a refresher) must be added
  to `asks_only`, and a new place where an answer is marked must record it through
  `Concepts::record`, which puts the idea back in sight. Err towards "in sight": a missed
  proof costs the learner one more review, a false one tells them they know what they don't.
- Turning a memory card shows its idea (`Message::FlashShow` calls `explained`), so a quick
  check answered soon after is not proof and puts no old mix-up right.
- A check asked for with `/quiz` is as the reply before it was: under a lesson the
  explanation is still on screen, so it is not proof.
- A new way to answer from memory (a new check kind in reviews, voice) should give proofs
  only when it is graded strictly; say so in the prompt as the refresher rule does
  ("judged strictly").
- Old files have no `rested`: `Concept::rested` falls back to the gap since the evidence
  before it. Never rename `rested` or `shown`.
- Keep the day's success visible: "Landed today", the "“…” landed" Activity line and the
  one line under the tally are there so that a stricter bar does not read as no progress.
- Check it headless with `scripts/age_learner.py` (the headless skill's "Proof of
  learning"): a lesson check lands the idea, the same state two days older turns solid on
  a right review answer or a refresher answered from memory.

## Changing wrap up

- The first reply only asks: no summary, no explanation, or the recall is lost.
- Every idea asked about gets a level in the recall block, skipped ones `not_yet`, with
  the same concept names, so the evidence reaches the right concepts.
- "Wrap up · " is a heading line like the refresher's and the teach-back's: it is in
  `Conversation::title`, `ask()`'s Activity title and the chat bubble's label.

## Changing ordering checks

- Only for things with one sensible order (a process, a sequence of events, cause and
  effect); 3 to 7 short steps. Never order by taste or importance.
- The block lists the steps in the right order; the app shuffles them (never into the
  right order) and keeps the shuffle stable while the card is open (`Order::seed`).
- Claude is told the first pair put the wrong way round and asked to explain why the
  earlier step must come first: what it makes possible, not just "it comes first".
- The answer stays a plain message ("My order: …") that `Order::read` reads back.

## Changing fill in the blank

- Grade kindly but honestly: forgive what doesn't change the meaning (case, punctuation,
  "the", a typo, "0.5" for "1/2"), never a different word or number. A misspelt right
  answer counts as right and is shown with the spelling.
- "I don't know yet" must stay a calm, first-class answer: it is better than a guess, and
  Claude teaches the idea as new rather than correcting a mistake.
- Use a blank after the multiple-choice check has gone right: recall is harder than
  recognition, and success first keeps it encouraging.
- Answered blanks join the review deck as `checks::Check::Blank` and are typed again in
  reviews, graded by the same `Blank::grade`. A new kind of check gets its own `Check`
  variant with its own serde key (never rename `quiz` or `blank`: saved decks use them),
  a way to show it in `review_card`, and its answer in `Review` (`was_right`,
  `ask_about`).

## Changing memory cards

- A card is one fact with a plain answer. Reviewing is retrieval and spacing, the two
  best-supported practices in the review; a card must be answerable without its chat.
- The learner marks their own card, so it moves on the ladder (`Deck::record`) but is
  never evidence for its idea (rule 9): `review_answered` returns before
  `record_concept` for a `Check::Flash`. Don't add evidence from a self-mark.
- The Hint is a cue, never the answer: the house and the object's picture, not its title
  (the title names the idea). The card's idea ("From …") shows only once it is turned,
  for the same reason. A hint or **Half** keeps the wait, like a hinted check.
- Claude's cards are first due `RETRY_AFTER` after the lesson; the learner's own at once.
  A front the deck already has is left alone (`add_card` returns `None`), history and all.
- Cards are edited and deleted only in the Cards panel, which closes any review first
  (`ToggleCards`): removing a card shifts the deck's indices under a running review.
- Due counts: `Deck::due_count` is everything a review would ask; `due_kinds` splits it
  for the words (`checks::due_words`) and the two badges (Chats: quick checks, Cards:
  memory cards). They are not checked by Claude (`verify`) and have no Report a mistake.
- Packs only sort cards for the learner (`Flash::pack`, `Deck::{packs, in_pack,
  due_in_pack}`); they never change a card's schedule. Compare names with
  `flash::same_pack` and keep the first spelling. The full review still takes every due
  card; **Review N in this pack** takes one pack's. Claude's cards go in the pack named
  after the block's `topic`, so the prompt asks for the same topic each time.
- The Cards panel has two tabs (`cards::Tab`): **Created by me** (`Deck::is_mine`: the
  learner typed it, or kept it; a card with no chat counts too) and **Generated**
  (Claude's). They share the packs, the picked pack and the one review. **Keep as mine**
  on a generated card (`Deck::keep_as_mine`) moves it across with its schedule untouched;
  **More like this** on the learner's own card (`Message::CardMore`, `flash::more_like`)
  asks Claude, in a new chat, for three more in the same pack, which land in Generated.
  Editing a card never changes its tab. The form shows on Created by me only.
- The mock's lesson ends with three cards (two with palace objects, one with a hint in
  words); it answers "Make me 3 more memory cards like this one" with three cards in
  the pack named; the prompt's example block must parse (a test checks it).

- **Picture cards** (Anki's image occlusion): `Flash::picture` holds the picture, its boxes
  (`Cover`, in thousandths of the picture so they fit any size) and the box asked. Make
  them only with `flash::occlusion`, one card per labelled box, every box covered on each
  ("hide all, guess one": the other labels can't give the answer away). The editor is
  `occlude.rs` (opened from the composer's photo); the face draws the picture as an image
  widget under a canvas, since a canvas draws its own images above its shapes. Editing a
  card's words keeps its picture (`Deck::edit_card`).

## Changing mixed practice

- Never reveal which idea a question tests before it is answered: not in the question,
  not in the teaching line (hidden by `practising`). Telling ideas apart is the practice.
- Each check's teaching block uses the idea's exact concept name, so the quiz evidence
  reaches it; the practice needs no evidence kind of its own.
- Ideas seen in the last hour (`practice::RESTED`) are left out: practice right after
  learning feels easy and teaches little. Ideas still at Learning belong to the pick-up
  card, not here.
- Interleaving helps most when the ideas are easily confused (g = 0.42 in the review);
  mixing unrelated ideas adds little, because nothing has to be told apart. Keep related
  ideas (`Concepts::related`) ahead of unrelated ones in `pick`, and keep the request's
  wording in step with `practice::close`.
- New headed messages go in `mnemo_core::chat::headed`, which the title, Activity and
  bubble label all use.

## Changing "Use it somewhere new"

- Never name the idea before the answer is graded: not in the request, the title, the
  teaching line or a hint. Spotting which idea fits is the skill being practised.
- The first hint points at one feature and stops. Saying what to count or compare gives
  the method away (seen with real Claude), and the hint ladder's general rules invite it.
- A new situation shares the reasoning, not the parts: a belt and wheels in a biscuit
  factory is still the engine.
- Offer it only for ideas already solid. Varied examples help people who have the idea;
  this is not a first lesson.
- Used without a hint, it counts as an answer from memory. Failing never counts against the
  idea, and the card says so: recalling an idea and noticing it applies are different skills.
- The situation is kept with the idea and told to Claude, so the next one is different.
- Don't promise more than the evidence: better use of the ideas taught, not a sharper mind.

## Changing old mix-ups

- The record is a note for the learner and Claude. It never changes an idea's status or its
  schedule, because no trial shows that remembering the particular mistake helps.
- Speak of a mix-up only when it is *held* (picked while sure, or on two occasions). A single
  unsure slip is not a belief.
- Name the old idea only after the answer, never before: a warning beforehand gives it away.
- A returning mix-up asks the learner to say why the right one wins; keep that production.
- A quick check left unanswered shows its right option once the learner has sent two more
  messages, because a wrong option read and never corrected can be remembered as true.

## Changing prerequisites

- A foundation is named exactly as Claude would name it when teaching it, so it links
  to that concept once taught; one never taught shows as "not taught yet" / "not yet".
- Only weak or missing foundations reach Claude's context: solid ones add nothing.
- Fixing a foundation helps everything on top of it, so anything that picks what to
  revisit should prefer foundations of other weak ideas.

## Changing confidence

- Asking how sure is always optional: no pill chosen means the answer is read as before.
- A confident error is treated as the most valuable correction, never as a failure to
  scold; a right guess is not knowledge (`Evidence::sign` gives it 0), so it can never
  make an idea solid or mastered.
- The suffixes are matched in `quiz::confidence` and in the mock; change them together.
- Reviews ask too (`chat::sure_row`), and every check records `sure` / `guessed`, so
  calibration covers both. Say nothing about calibration below `CALIBRATION_MIN`
  answers in a group: a single miss is not a pattern.
- The same goes for " · N ruled out" (`quiz::ruled_out`), which comes before the
  confidence suffix. A hint may only rule out wrong options and must leave two, so the
  learner still makes the choice; a right answer after one is never full evidence.

## Changing hints

- A hint never contains the answer; each ends by asking the question again. Keep the
  ladder short (two hints, then the worked answer) so struggle stays productive.
- Hints on recall checks give a cue, never the answer: a blank's first letter and length
  (only the length for words of three letters or fewer, the digit count for numbers),
  an ordering check's first step. One hint per check; the learner still produces the
  rest. The answer carries the suffix (" · with a hint", " · first step given"), matched
  in `Blank::hinted` / `Order::hinted` and in the mock; change them together.
- A right answer after any hint is half evidence (`helped: true`, sign 0) and, in the
  deck, `checks::Outcome::Helped`: a half grade that keeps the check's wait instead of
  stepping it up. Never let a hinted right count as full recall.
- The hint messages are matched exactly (`HINTS`), in the app and in the mock; change
  them together, and the prompt quotes them.
- The worked answer ends with a similar question, so the learner still produces one.
- **Show me** never sends straight away: it asks for the learner's try first (attempt
  mode), and the worked answer follows in the same reply, against the try. Generating an
  answer before seeing one helps only when the answer follows promptly, so never make the
  try a separate round trip. Keep **I can't start** as an equal way out: a learner with no
  idea where to begin should not be made to type something. "My try: " and
  `CANT_START` are matched in `hint_step` and in the mock; change them together.

## Changing teach-back

- What Claude must do with an explanation lives in the prompt's "Teaching it back"
  section (`tutor.rs`); its example block must parse (a test checks it). Keep the rules
  that matter for learning: judge the idea, not wording or spelling; never invent a
  mistake; quote what the learner actually wrote; fix only the most important gap, the
  adaptive way; tag the teaching block to match the level so the learner profile learns
  from it.
- The explanation stays an ordinary chat message (no separate store), so it shows in the
  conversation, survives reopening and is what Claude reads. If the heading changes,
  change `feedback::HEADING`, the prompt (it embeds `HEADING`'s words) and the mock.
- Teach-back is free text the learner writes, so it is the strongest signal of
  understanding the app gets: prefer offering it after a concept seems to have landed
  (the chip sits next to **I get it**) rather than as the first check.
- The offer card (`chat::teach_back_offer`, `teach_back_card`) does that automatically:
  it shows only on a finished reply tagged `understood` with nothing else open, and never
  for an idea already taught back in the chat, solid at its last teach-back, or closed
  with × (`App::teach_offer_closed`, session only). Keep it to one offer at a time and
  drop the chip's own Teach it back while it shows, so there is a single way in.

## Checking

1. `cargo fmt`, `cargo clippy --workspace --all-targets` (zero warnings),
   `cargo test --workspace`.
2. Headless with the mock (`headless-app-verification` skill, "Adaptive teaching with the
   mock"): ask a question, wait for the reply, check the "Explained …" line and the two
   controls; open the picker (already-tried approaches must be missing); pick one; press
   **I get it**. For quick checks, pick a wrong option and then the right one in a new
   chat (see that skill's "Quick checks with the mock"). Then check `Learner/learner.json` next to `Projects`, the Activity steps,
   and the "Teaching so far" text in the mock's request log.
3. Look at every screenshot: lyrics on separate lines, the controls only under the latest
   finished reply, nothing under a stopped or streaming one.

## Mistakes made before (avoid them)

- Opening the picker before the reply finished streaming: the row isn't there yet, so the
  click lands elsewhere and the run silently tests something else. Wait for the reply.
- Song lyrics ran into one paragraph: Markdown joins single line breaks. Fixed with
  `keep_quote_lines` and by asking for lyrics as a blockquote.
- Activity said "… this time" for a reply that only confirmed understanding; when the
  signal is `understood`, name the approach that *landed* (the one before).
