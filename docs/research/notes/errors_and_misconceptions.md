# Errors and misconceptions: correcting them, why they return, what holds the correction

Tags: [abstract], [full text], [secondary] = what was opened (22 December 2026). Grades: **A** several consistent studies or a meta-analysis with delayed tests; **B** a few good studies; **C** single, small or indirect; **D** disputed or failed. "Not in abstract" means the size could not be read, because journal sites were blocked. Already settled in `mnemo/docs/research` and not repeated: refutation text g = 0.41, feedback that explains, errorful generation, interleaving.

## 1. Is "no memory of which misconception was held" Mnemo's biggest gap?

### Takeaway
**Partly supported; "biggest" is not.** Good evidence says corrections fade, confident errors return as the *same* error, and re-testing helps prevent it. No study found shows that *storing which* wrong belief was held adds learning beyond spaced re-testing of the right idea. The nearest direct tests are mixed.

### Cited Findings
For the suspicion:
- One week after feedback, fewer errors stayed corrected. Failed corrections were sometimes the original error, more often when it had been held confidently — [Butler, Fazio & Marsh 2011, abstract](https://doi.org/10.3758/s13423-011-0173-y). **B**
- Preregistered, N = 375, adults with strong psychology misconceptions. An AI dialogue aimed at the person's own misconception beat a textbook refutation at once (9.8 points on the belief scale) and at 10 days (12.2). At 2 months the 8.1-point gap was no longer reliable (95% CI −17.3 to 1.1; p ≈ .10). Both still beat a neutral chat (by 20.0 and 11.9 points). Return was modest: raw belief after the AI dialogue went 91 (before), 52 (after), 50 (10 days), 57 (2 months). The authors call for spaced reinforcement, which they did not test — [Corbett & Tangen 2025, full text](https://export.arxiv.org/abs/2506.09292). **B**
- Refutation picked by algorithm to fit each teacher's misconceptions beat expository text, while common refutation did not (N = 129, pre/post) — [2022, abstract](https://doi.org/10.1111/jcal.12671). **C**

Against it:
- Three algebra tutoring studies: remediation built on the student's own inferred error was "not clearly more effective" than simple reteaching; both beat no tutoring — [Sleeman et al. 1989, abstract](https://doi.org/10.1207/s15516709cog1304_3). **B**
- Many diagnosed algebra "bugs" were unstable, and stable ones were infrequent — [ETS 1992, abstract](https://doi.org/10.1002/j.2333-8504.1992.tb01489.x). **C**
- Personalised refutation worked best for teachers who held the misconception but caused the most backfire in those who did not (N = 336) — [2026, abstract](https://doi.org/10.1007/s10648-026-10116-9). **C**

### Inferences
- Mnemo already brings missed checks back on a spaced schedule and counts lapses (`crates/mnemo-core/src/checks.rs`). That probably supplies most of the protection.
- A misconception record is cheap and reasonable: it lets a later check include the old lure, lets feedback name the earlier mistake, and shows real relapse. Describe it as a **promising extension**, not as proven.
- One wrong tap is weak evidence of a belief. Record it as "held" only when the learner was sure, or made the same error on two different questions. Otherwise say "some people think…".
- Mnemo could answer the open question itself: for half the corrected ideas, make the later check carry the old misconception; for the other half, use a standard check. Compare unaided results at 30 to 60 days.

### Gaps
- No trial found of software that remembers misconceptions and re-checks for the same one weeks later.
- A two-year study of fraction misconceptions ([2026](https://doi.org/10.1016/j.learninstruc.2026.102454)) bears directly on stability, but its estimates could not be opened.

## 2. Do misconceptions persist beside the correct idea?

### Takeaway
The behavioural finding is solid (**A**): slower, less accurate answers where intuition and science disagree, even in experts. The "inhibition" reading of brain scans is weaker (**C**).

### Cited Findings
- Slower and less accurate across 10 domains — [Shtulman & Valcarcel 2012, abstract](https://doi.org/10.1016/j.cognition.2012.04.005).
- The lag was larger in 48 older adults (mean 65) than in 104 younger ones, and present in professional scientists — [Shtulman & Harrington 2015, abstract](https://doi.org/10.1111/tops.12174).
- Extended to mathematics by another group (62 students). Interference was linked to mathematics achievement, **not** to general inhibitory control — [2021, abstract](https://doi.org/10.1016/j.cognition.2021.104789). In 30 mathematicians and 31 controls, experts were less affected but not immune — [2022, abstract](https://doi.org/10.1016/j.tine.2022.100194).
- 25 physics PhDs judging physics: 80.6% correct on counterintuitive statements against 96.3% on matched ones, and 4,181 ms against 3,542 ms. Frontal activity was higher, but the authors name reverse inference as a main limitation, and the voxel threshold was liberal (p < .005 uncorrected) — [2021, full text](https://doi.org/10.1038/s41539-021-00091-x). Similar pattern in 17 chemistry professors — [2020, abstract](https://doi.org/10.3389/feduc.2020.542458).
- Practice at pausing before answering ("Stop and Think", primary pupils): the efficacy trial (89 schools, 6,672 pupils) reported about +2 months in science and +1 in maths, though its evaluator would not conclude overall effectiveness. The larger trial (173 schools, 14,718 pupils) found +2 months in science and nothing in maths — [EEF, secondary](https://educationendowmentfoundation.org.uk/projects-and-evaluation/projects/learning-counterintuitive-concepts). **B for science, D for maths; children only**
- Order: with 558 pupils in grades 5 and 6, teaching the right idea *before* the conflict did better than conflict first. Quasi-experimental; some effects weak — [Potvin et al. 2015, abstract](https://doi.org/10.1002/tea.21235). **C**

### Inferences
- Aim for the correct idea to win, not for erasure, and tell learners the old hunch may still pop up.
- A "first hunch may be wrong" pause is unproven in adults.

### Gaps
- No large preregistered replication of the speeded task was found.

## 3. Hypercorrection and the return of corrected errors

### Takeaway
Hypercorrection replicates well (**A**), but the advantage is not permanent. One study says a test straight after feedback blocks the return (**C/B**: strong fit with retrieval practice, but a single paper).

### Cited Findings
- Described as "replicated many times", in young adults and children, but diminished in older adults — [2013, abstract](https://doi.org/10.1080/13825585.2012.754399). Found in a university class — [2018, abstract](https://doi.org/10.1080/09658211.2018.1477164).
- A dissertation reported corrected high-confidence errors staying corrected at one week — [Fazio 2010, abstract](https://dukespace.lib.duke.edu/items/d6ab09ca-f55c-4efb-9d32-2788bc5838b2/full). This sits awkwardly with the 2011 paper.
- **Testing immediately after feedback greatly improved memory for the correct answers and blocked the return of the errors** — [Metcalfe & Miele 2014, abstract; size and N not in abstract](https://doi.org/10.1016/j.jarmac.2014.04.001).
- Memory for the feedback and for the original response, not confidence or surprise, predicted correction — [2018, two experiments, abstract](https://doi.org/10.1080/09658211.2017.1344249).
- Outside education: N = 612, 16 myths and 16 facts, one-month delay. Forgetting of the correction quadrupled, and memory explained 66% of the variance in belief returning. The authors infer that repeated corrections could help — [Swire-Thompson et al. 2023, abstract](https://doi.org/10.1016/j.cognition.2022.105276). **B**
- A more detailed explanation gave more lasting belief change — [2017, abstract](https://doi.org/10.1037/xlm0000422). A refutation with an explanation beat a bare refutation at one week, because it was believed more — [2017, two experiments, abstract](https://doi.org/10.1037/xlm0000322). **B**

### Inferences
- Return is mostly *forgetting the correction*, not stubbornness. Remedy: explain, make the learner produce the correction before moving on, then space it.
- "Sure and wrong" deserves priority: easiest to fix today, most likely to return as the same error.

### Gaps
- No meta-analysis of hypercorrection, and no test of return beyond one week in education, was found.

## 4. Refutation: does it last, and does naming the wrong idea backfire?

### Takeaway
It lasts to about a month (**A**). Fear of familiarity backfire is not a reason to avoid naming the error (**A** against backfire).

### Cited Findings
- Effects by test time: same day g = 0.39 (17 comparisons), 2 to 7 days 0.38 (11), 8 days to 1 month 0.43 (13), over 1 month 0.56 (only 2; CI 0.05 to 1.07) — [Schroeder & Kucera 2022, full text](https://doi.org/10.1007/s10648-021-09656-z).
- **Shrink it for bias:** trim-and-fill lowers the overall 0.41 to **0.28** (CI 0.16 to 0.39), and dissertations averaged 0.11, not significant (Egger's test was clean) — same source.
- Backfire: a replication of a vaccine-myth study found none, immediately or after 7 days — [2023, abstract](https://doi.org/10.1371/journal.pone.0281140). In two studies (N = 388 and 532) no item backfired beyond control; apparent backfire tracked unreliable measures — [2022, abstract](https://doi.org/10.1037/xge0001131). Correcting myths people had not met did not backfire (N = 1,156) except in mixed results among sceptics — [2023, abstract](https://doi.org/10.1186/s41235-023-00492-z).
- Exception: the 2026 teacher study in section 1, where personalised refutation hurt non-holders on an identity-laden topic.

### Inferences
- Say: the wrong idea, that it is wrong, why it tempts, why the right idea holds.

### Gaps
- Tutor-delivered (rather than written) refutation has little delayed evidence beyond Corbett & Tangen.

## 5. Does recalling the earlier mistake help?

### Takeaway
Yes, when the error is remembered *together with* its correction (**B**). If the correction is lost, the error is what remains.

### Cited Findings
- Error generation helped only when the original error was also recollected at the final test. For unrelated errors that were not recalled, it did harm — [Metcalfe & Huelser 2020, abstract](https://doi.org/10.1016/j.neuropsychologia.2019.107296).
- No hypercorrection when the first error was not recalled; seeing the error again with the feedback improved later recall (idioms; 5-minute test) — [2024, abstract](https://doi.org/10.1007/s00426-024-01937-w).
- Reminding people of the false statement just before correcting it improved recall and belief accuracy (two experiments, N = 96 each; short term) — [Wahlheim et al. 2020, abstract](https://doi.org/10.1177/0956797620952797). Repeated in younger and older adults, with fewer intrusions — [2026, abstract](https://doi.org/10.1037/pag0001054). In three preregistered experiments (N = 884), re-showing the false image during the correction still helped at one week — [2026 preprint, abstract](https://doi.org/10.31234/osf.io/edpkx_v1).
- Limit: when the correction was noticed but later forgotten, repeated exposure to the false version *increased* memory errors — [2024, abstract](https://doi.org/10.1186/s41235-024-00585-3).

### Inferences
- Pair them always: "Earlier you picked X because…; it is Y because…". Ask "what did you think before, and why was it wrong?" only with the correction shown straight after.

### Gaps
- Mostly news headlines and word learning, and recall of the error is correlational. No classroom test of asking learners to recall their old misconception was found.

## 6. Do multiple-choice lures plant false beliefs?

### Takeaway
Yes, a little, if there is no feedback (**A**). Feedback greatly reduces it (**B**).

### Cited Findings
- More lures read meant a smaller testing benefit and more lures produced later as answers — [Roediger & Marsh 2005, abstract](https://doi.org/10.1037/0278-7393.31.5.1155). Benefits still outweighed costs overall — [2007, abstract](https://doi.org/10.3758/bf03194051).
- Both effects shrink but survive one week — [Fazio et al. 2010, abstract](https://doi.org/10.3758/mc.38.4.407).
- Immediate and delayed feedback both raised correct answers and cut lure intrusions on a delayed recall test — [Butler & Roediger 2008, abstract](https://doi.org/10.3758/mc.36.3.604).
- Second graders: on hard questions without feedback the costs outweighed the benefits; immediate correct-answer feedback removed the harm — [2012, abstract](https://doi.org/10.1080/09658211.2012.708757).

### Inferences
- Never leave a check unanswered or unexplained: if the learner skips or closes it, show the answer. Finish with recall without options.

### Gaps
- No meta-analysis of the negative effect was found.

## 7. Contrasting the confusable pair; finding the mistake in someone else's work

### Takeaway
Small on average (**A**), larger with explanation; one tutor study and its replication found the gain only on the delayed test (**B**).

### Cited Findings
- 42 papers, 177 effects: **g = 0.136** against correct examples or problem solving. Better with self-explanation prompts or explanations of the error — [2025 meta-analysis, abstract](https://doi.org/10.3102/00346543251390901).
- Web tutor, decimals, 390 middle-school pupils: no immediate difference, d = 0.33 a week later, replicating a study of 208. Pupils *liked it less* (d = 0.21) — [2015, abstract](https://doi.org/10.1007/s40593-015-0064-x).
- Null: 75 undergraduates, fractions tutor — [2020, abstract](https://doi.org/10.5964/jnc.v6i3.310).
- Right beside wrong beat two right examples, reducing misconceptions (N = 74, grades 4 and 5) — [2012, abstract](https://doi.org/10.1016/j.learninstruc.2011.11.001). **C**
- Making *deliberate* errors: two preregistered replications of the memory benefit failed — [2025, abstract](https://doi.org/10.1037/xge0001707). Original-style benefits continue for reasoning tasks (N = 276) — [2026, abstract](https://doi.org/10.1007/s11251-026-09819-x). **D**

### Inferences
- "Spot the mistake" suits a *later* session: show the learner's old error as someone else's work, ask where and why, then explain.

### Gaps
- No study found that used the learner's own past error presented this way.

## 8. Emotion: threat, shame, error climate

### Takeaway
Shame goes with lower achievement, but the causal evidence for lost learning is thin and one headline result is disputed. Treating errors as part of the task is supported in training.

### Cited Findings
- "Failure undermines learning" (five studies, N = 1,674), blamed on ego threat; learning from *others'* failures was unaffected — [2019, abstract](https://doi.org/10.1177/0956797619881133). A commentary shows the scoring confounds failure with answering consistently, and the effect appears *without any feedback* — [2025, abstract](https://doi.org/10.1177/09567976251333666). **D**
- Rewording feedback from "you were wrong" to "the answer was wrong" did not help, over two randomised experiments — [2022 preprint, abstract](https://doi.org/10.31219/osf.io/97qcb). **C**
- Shame and mathematics achievement: mean r = −.291, correlational — [2025 meta-analysis, abstract](https://doi.org/10.1007/s11858-025-01651-w).
- 1,641 pupils over two years: reactions to errors worsened, less so where the class error climate was positive (self-report) — [2024, abstract](https://doi.org/10.1111/bjep.12697). **C**
- Training that encourages errors: d = 0.44 (24 studies, N = 2,183), 0.56 on transfer after training; much of it compared with error-avoidant training — [Keith & Frese 2008, abstract](https://doi.org/10.1037/0021-9010.93.1.59). **B**
- Algebra classes (two cohorts of about 88): teaching built on pupils' own errors gave faster learning per hour, inconsistent across teachers. Discussing *why* the error arose beat lecturing on the right solution — [2025, abstract](https://doi.org/10.1111/bjep.12651). **C**

### Inferences
- Keep the record private and neutral ("an idea worth re-checking"), never a list of failures. Show wins ("you used to think X").

### Gaps
- No trial found of shame-reducing design in tutoring software with a learning outcome.
