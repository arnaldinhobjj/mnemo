"""A stand-in for the Anthropic Messages API and Google's Interactions API (Gemini Omni Flash
video), for checking the chat and explainer videos without real keys or cost.

Run:  python3 scripts/mock_claude.py 8765 /tmp/requests.log
Then start the app with ANTHROPIC_BASE_URL=http://127.0.0.1:8765 and connect with the key
sk-ant-test-key-1234 (any other key gets a 401, to check the error path). Every request is
appended to the log file as JSON (path, headers, body) so you can check what the app sent.
The reply streams slowly (SSE, like the real API) and includes an animation block, a
memory palace and an explainer video storyboard. A question about the Moon gets a lesson
with a scene the tutor drew itself (a ```scene block: the Sun, the Earth and the Moon going
round it). A question about thunder gets a lesson with an 8-bit video the app draws itself
(no video key, no cost).

Before a lesson: when the app's context says "This message opens a new chat at" Working
depth or deeper and names no Engineering ideas, the reply is two questions in a `diagnose`
block; the answers ("Before we start: …", or "Skip the questions…") get a lesson pitched
from the basics, to the gaps or ahead, with `start` in its teaching block.

Videos: also set GOOGLE_GEMINI_BASE_URL=http://127.0.0.1:8765 (key test-gemini-key) and
MNEMO_VIDEO_POLL_MS=1000 so the app polls quickly. Each clip is "made" after 3 polls (set
MOCK_VIDEO_POLLS on the mock for slower clips, e.g. to test Cancel) and is
a short ffmpeg test pattern: odd-numbered jobs come back inline (base64 `data`), even ones as
a `uri` to download, so both paths get used. A prompt containing BLOCKME comes back held by
the safety filter. POST /v1beta/interactions/{id}/cancel stops a running job (its status
becomes "cancelled"). MOCK_VIDEO_FLAKY=N makes the first N clip starts answer 429 (with
Retry-After: 3) and each clip's first poll answer 503, to check retrying. A start may send a
reference still (input as a list of text and image items, task reference_to_video);
MOCK_NO_REFERENCE=1 refuses those with a 400, to check the app falls back to words alone.

Research first: a request whose system prompt starts as the research agent's gets two web
searches (server_tool_use and web_search_tool_result blocks, three pages) and then a paper.
The first draft cites a fourth page the searches never returned, so the app's own check
fails it and the reviewer (told so in
<automatic_check>) sends it back; the rewrite is clean and passes. A question with
"perpetual" never gets a clean rewrite, to check a paper that does not pass. The tutor's
reply cites the paper ([1], [2]) when its context holds "Research paper for this chat".

AI team: a request whose system prompt starts as the orchestrator's is a `route` task
(quick check, test me or quiz go to the examiner; cards to the card maker; an answer, a
try, a teach-back or a hint to the coach; the rest to the tutor) or a `check` task, which
passes every draft except two: a draft saying petrol "holds more energy" (the first
answer to a question with "octane") is sent back to the tutor once and the rewrite passes;
any draft answering a question with "stubborn" is sent back every time, to check that the
app stops at its limit.

Busy Claude: MOCK_CLAUDE_BUSY=N makes the first N Messages API requests answer 529
overloaded_error, to check that the app waits and tries again (set MNEMO_CLAUDE_RETRY_MS
for short waits).

Local AI: the same server speaks the OpenAI chat API without a key, for the app's local
AI (address http://127.0.0.1:<port>/v1): GET /v1/models lists llama3.2 and qwen3:8b, and
POST /v1/chat/completions streams the same replies as the Claude side. MOCK_LOCAL_KEY=k
makes both answer 401 unless sent `Authorization: Bearer k`, to check the Key box.
MOCK_LOCAL_BUSY=N makes the first N chat requests answer 503 "Loading model", to check the
local AI is asked again. qwen3:8b thinks first (in `reasoning_content`, as LM Studio sends it).

Thinking and tokens: every reply starts with a thinking block that lasts MOCK_THINK_SECS
(0.8 s by default; set 8 to screenshot "Claude is thinking… 5 s"), and reports token counts
like the real APIs (input about a quarter of the request's characters; the system prompt
written to the cache on first sight and read from it after; on the local side only when
asked with `stream_options.include_usage`).
"""
import base64, json, os, re, subprocess, sys, tempfile, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

GEMINI_KEY = 'test-gemini-key'
POLLS = int(os.environ.get('MOCK_VIDEO_POLLS', '3'))
FLAKY = {'starts': int(os.environ.get('MOCK_VIDEO_FLAKY', '0'))}
FLAKY_POLLS = FLAKY['starts'] > 0
BUSY = {'left': int(os.environ.get('MOCK_CLAUDE_BUSY', '0'))}
LOCAL_BUSY = {'left': int(os.environ.get('MOCK_LOCAL_BUSY', '0'))}
THINK_SECS = float(os.environ.get('MOCK_THINK_SECS', '0.8'))
# How long a video ordered on a call takes to be written, before its words stream.
VIDEO_SECS = float(os.environ.get('MOCK_VIDEO_SECS', '6'))
# System prompts seen before: their tokens are read from the cache.
CACHED = set()
JOBS = {}  # id -> {"polls": n, "blocked": bool}

def make_clip():
    """A 2-second 1280x720 test pattern with a tone (H.264 + AAC, like the real clips),
    made once."""
    path = os.path.join(tempfile.gettempdir(), 'mnemo-mock-clip-av.mp4')
    if not os.path.exists(path):
        subprocess.run(['ffmpeg', '-loglevel', 'error', '-y',
                        '-f', 'lavfi', '-i', 'testsrc=duration=2:size=1280x720:rate=24',
                        '-f', 'lavfi', '-i', 'sine=frequency=440:duration=2',
                        '-pix_fmt', 'yuv420p', '-c:v', 'libx264', '-c:a', 'aac', '-shortest', path],
                       check=True)
    with open(path, 'rb') as f:
        return f.read()

REPLY = """Think of a **camshaft** as a row of little bumps on a spinning rod. Each bump, a **lobe**, pushes a valve open as it comes round, then lets the spring close it.

```animation
cam-valve
```

1. The crank turns the camshaft through the timing chain, at **half** crank speed.
2. A lobe presses the valve down: the valve opens.
3. The lobe passes, and the **valve spring** snaps it shut.

**Memory palace**

1. **Front door:** a grandfather clock dripping honey, with a giant egg-shaped gear on top that rolls round and shoves the door open: the *lobe* opening the valve.
2. **Hallway:** a bed covered in snow with a magnet on top that snaps the door shut behind you: the *valve spring*.
3. **Kitchen:** a stove covered in spaghetti with an alarm clock on top, ticking once for every two turns of the oven fan: *half speed*.

```palace
{"topic": "Cars", "items": [
 {"title": "Cam lobe", "image": "A grandfather clock dripping honey with a gear on top", "base": "grandfather clock", "covering": "honey", "on_top": "gear", "content": "A **cam lobe** is an egg-shaped bump on the camshaft. As the shaft turns, the lobe's nose pushes the valve open; as it passes, the valve closes again. The lobe's shape sets how far and how long the valve opens.\\n\\nThe honey drips as slowly as the lobe turns; the gear on top is the camshaft."},
 {"title": "Valve spring", "image": "A bed covered in snow with a magnet on top", "base": "bed", "covering": "snow", "on_top": "magnet", "content": "The **valve spring** pulls the valve shut once the lobe has passed, and keeps it pressed against its seat so the cylinder seals.\\n\\nThe magnet snaps things shut like the spring."},
 {"title": "Half speed", "image": "A stove covered in spaghetti with an alarm clock on top", "base": "stove", "covering": "spaghetti", "on_top": "alarm clock", "content": "The camshaft turns at **half** the crankshaft's speed, because each valve opens once per four-stroke cycle, which takes two crank turns.\\n\\nThe alarm clock rings once for every two turns of the oven fan."}
]}
```

Walk it back from the door: what does each stop mean?

Quick check: why does the camshaft turn at half the crank's speed?

```cards
{"concept": "Why the camshaft turns at half speed", "topic": "Cars", "cards": [
 {"front": "How fast does a camshaft turn compared with the crankshaft?", "back": "At half the crankshaft's speed.", "palace": "Half speed"},
 {"front": "What closes an engine valve once the cam lobe has passed?", "back": "The valve spring.", "palace": "Valve spring"},
 {"front": "What is the egg-shaped bump on a camshaft called?", "back": "A lobe.", "hint": "It shares its name with part of your ear."}
]}
```

```video
{"subject": "Design and Technology", "title": "How a camshaft opens valves", "cast": "A bright orange camshaft with one egg-shaped lobe and a small silver valve; deep navy background with teal accents", "scenes": [
 {"visual": "A long rod with egg-shaped bumps spins slowly in a dark blue space; a small round valve character bobs down each time a bump passes under it", "narration": "A camshaft is a spinning rod with bumps called lobes, and each lobe pushes a valve open."},
 {"visual": "Close up: a coiled spring squeezes as the valve opens, then springs back and pulls the valve up against a round seat with a soft glow", "narration": "Once the lobe passes, the valve spring snaps the valve shut and seals the cylinder."},
 {"visual": "A big gear and a gear twice its size turn together on a chain; the small gear turns twice for every turn of the big one", "narration": "The camshaft turns at half the crank's speed, so each valve opens once every two turns."}
]}
```"""

BLANK = """

```blank
{"prompt": "The camshaft turns at ___ the speed of the crankshaft.", "answers": ["half", "1/2", "one half"], "why": "Each valve opens once every two crank turns, so the cam needs half the crank's speed."}
```
"""
ORDER = """

```order
{"prompt": "Put the four strokes in the order they happen.", "steps": ["Intake", "Compression", "Power", "Exhaust"], "why": "The mixture has to be drawn in and squeezed before the spark can burn it, and burnt gas has to leave before fresh air comes in."}
```
"""
TEACH = '\n\n```teaching\n{"concept": "Why the camshaft turns at half speed", "approach": "%s", "learner": "%s", "builds_on": ["The four-stroke cycle"], "subject": "Engineering"}\n```'

CYCLE = """An engine breathes in four strokes: **intake** (the piston goes down and pulls in air and fuel), **compression** (up, squeezing it), **power** (the spark fires and pushes the piston down) and **exhaust** (up, pushing the burnt gas out).

That's two trips down and two up, so the crank turns twice for every cycle.

Which stroke is the only one that pushes the engine round?""" + '\n\n```teaching\n{"concept": "The four-stroke cycle", "approach": "steps", "learner": "%s", "subject": "engineering"}\n```'

PLANTS = """A leaf works like a tiny **solar kitchen**. Light is the energy, and the ingredients are water from the roots and carbon dioxide from the air.

Chlorophyll catches the light and uses it to build **glucose**, a sugar that stores the energy for later. Oxygen is left over and drifts out through the leaf's pores.

So a plant doesn't eat soil: it makes its own food out of light, water and air. Where does most of a tree's mass come from?""" + '\n\n```teaching\n{"concept": "How photosynthesis stores energy", "approach": "analogy", "learner": "new", "subject": "biology"}\n```'

SONG = """No worries, let's try it as a song.

**Two Turns, One Breath** *(to the tune of Twinkle Twinkle Little Star)*

> Crankshaft spins round, one, two,
> Four strokes later, then we're through.
> Every valve just opens **once**,
> So the cam turns **half** as much.
> *Chorus:* Two for the crank, and one for the cam,
> Half the speed is the timing plan!

The chorus carries the fact: two crank turns for every cam turn.

Does the chorus make it click? Why does the cam turn once while the crank turns twice?"""

GOT_IT = """Great, you've got it. Say it back in one line: what would go wrong if the cam turned at the same speed as the crank?"""

QUIZ = '\n\n```quiz\n{"question": "The crank turns 100 times. How many times does the camshaft turn?", "options": [{"text": "100", "why": "That would open each valve twice per cycle."}, {"text": "50", "why": "Right: it turns once for every two crank turns."}, {"text": "200", "why": "That mixes up which shaft is the faster one."}], "answer": 1, "variants": [{"question": "A camshaft has turned 30 times. How many turns has the crank made?", "options": [{"text": "15", "why": "That halves it the wrong way round."}, {"text": "60", "why": "Right: two crank turns for each cam turn."}, {"text": "30", "why": "That would mean both shafts turn at the same speed."}], "answer": 1}]}\n```'

MISCONCEPTION = """Close, but that would open every valve twice in each cycle. Let's look at it as a story.

**The lazy gatekeeper.** The crank is a runner doing laps; the cam is a gatekeeper who opens the gate once for every *two* laps, because the gate only needs to open once per cycle (intake, compression, power, exhaust), and the runner needs two laps for those four strokes.

So if the runner does 100 laps, how many times does the gatekeeper turn?"""

RIGHT = """Yes: 50. The camshaft turns once for every two crank turns, so each valve opens once per four-stroke cycle.

Now say it in your own words: why would the engine run badly if the cam turned as fast as the crank?"""

FEEDBACK = '```feedback\n{"concept": "Why the camshaft turns at half speed", "level": "partial", "right": ["The cam turns half as fast as the crank", "Each valve opens once per cycle"], "missing": ["Why: a four-stroke cycle takes two crank turns"], "mixed_up": ["The cam does not drive the crank; the crank drives the cam"]}\n```\n\n'

TAUGHT = """You have the key number right, and you tied it to the valves, which is the heart of it.

One thing to flip: the **crank drives the cam** (through the timing belt), not the other way round. Picture the crank as the engine's clock: it does two turns for every cycle, and the cam just follows, one turn per cycle.

Which shaft would you have to stop to stop the other one?"""

SOLID = '```feedback\n{"concept": "Why the camshaft turns at half speed", "level": "solid", "right": ["The crank drives the cam through the belt", "One cam turn per two crank turns", "So each valve opens once per cycle"]}\n```\n\nThat is a clear explanation you could give a friend. One edge case: a two-stroke engine has no camshaft at all. Why does it not need one?'

RECALL = """Good idea to come back to this. Before I explain anything, try it from memory:

**If the crank turns 600 times, how many times does each intake valve open, and why that number?**"""

RECALL_RIGHT = """Yes: **300**, and you gave the reason from memory: each valve opens once per cycle, and a cycle takes two crank turns.

New case: an engine idles at 800 crank turns a minute. How many times a minute does one exhaust valve open?"""

RECALL_PART = """You have part of it. The number is **300**: each valve opens once per cycle, and a cycle takes two crank turns, so 600 turns make 300 cycles.

Try it on a new case: the crank turns 1,000 times. How many times does each intake valve open?"""

HINT1 = """Think about one valve: how many times does it need to open in a full cycle of four strokes?

So: if the crank turns 600 times, how many times does each intake valve open?"""

HINT2 = """One cycle takes **two** crank turns, and the intake valve opens **once** in each cycle. How many cycles fit in 600 crank turns?

So how many times does each intake valve open?"""

WORKED = """1. A four-stroke cycle takes two crank turns (each turn is two strokes).
2. 600 crank turns is 600 ÷ 2 = **300 cycles**.
3. Each intake valve opens once per cycle, so it opens **300 times**.
4. That is why the cam turns at half the crank's speed: 300 cam turns, one opening each.

Your turn: if the crank turns 1,000 times, how many times does each exhaust valve open?"""

LUCKY = """Right: 50. Since you were guessing, here is why it is right, so next time you know rather than guess.

Each valve opens once per four-stroke cycle, and a cycle takes two crank turns. So the camshaft turns once for every two crank turns: 100 crank turns, 50 cam turns.

Quick one to make it yours: if the crank turns 40 times, how many times does the camshaft turn?"""

CONFIDENT = """That is one of the most common answers, and it makes sense at first: the shafts are joined, so it feels as if they should turn together. But if the cam turned 100 times, every valve would open twice per cycle, including on strokes where it must stay shut.

The right answer is **50**: one cycle is two crank turns, and each valve needs to open only once in it.

Picture the two shafts side by side: which one has to turn twice for the other's once?"""

WRAP_ASK = """Good idea: let's see what stuck. No scrolling back! In a sentence or two each, in your own words:

1. **The four-stroke cycle:** what are the strokes, and in what order?
2. **Why the camshaft turns at half speed:** how fast does it turn, and why?"""

DIAGNOSE = """Happy to. Two quick questions first, so I start in the right place for you.

```diagnose
{"questions": [
 {"question": "How many times does the crankshaft turn in one full four-stroke cycle?", "options": [{"text": "Once", "why": "One turn is only two strokes: down and up."}, {"text": "Twice", "why": "Right: four strokes, two per turn."}, {"text": "Four times", "why": "That counts each stroke as a whole turn."}], "answer": 1},
 {"question": "What do you think opens an engine's valves?", "options": [{"text": "Bumps on a turning shaft", "why": "Right: the lobes of the camshaft."}, {"text": "The spark plug firing", "why": "The spark only lights the mixture; it moves nothing."}, {"text": "Pressure inside the cylinder", "why": "Pressure holds the valves shut; it does not open them."}], "answer": 0}
]}
```"""

BASICS = """Good, that tells me where to begin: **from the ground up**, one small step at a time.

1. An engine works in a cycle of **four strokes**: intake, compression, power, exhaust. Each stroke is the piston going once down or once up.
2. Two strokes make one turn of the crank, so a full cycle is **two crank turns**.
3. Air gets in and burnt gas gets out through **valves**. A turning rod with bumps on it, the **camshaft**, pushes each valve open as a bump (a **lobe**) comes round; a spring shuts it again.
4. **Worked example:** each valve must open once per cycle. One cycle is two crank turns. So the camshaft has to turn once while the crank turns twice: **half speed**.

Now you try one."""

GAPS = """You already have the cycle right: **two crank turns** for the four strokes. So I'll skip that and fill the one gap.

It is a common idea that pressure in the cylinder opens the valves. It is **not so**: pressure pushes the valves *shut* against their seats. What opens them is the **camshaft**, a turning rod with bumps (**lobes**) that push each valve down as they come round; a spring closes it again.

Put the two together: each valve opens once per cycle, and a cycle is two crank turns, so the camshaft turns at **half** the crank's speed."""

AHEAD = """You know the basics already (two crank turns per cycle, and lobes on the camshaft open the valves), so I'll skip them and go to the harder part.

Try this before I explain it: on a real engine the intake valve opens a little **before** the exhaust valve has closed. Why might a designer want both open at once for a moment?

That moment is **valve overlap**: the outgoing exhaust gas helps pull the fresh charge in. How long it lasts is set by the shape and spacing of the lobes, which is why cam timing is specified in degrees of crank rotation: the cam turns at half speed, so 1° on the cam is 2° on the crank."""

SITUATION = """Here's one from a workshop.

A music box has a handle and a drum with one pin on it. The maker wants the pin to ring a bell **once for every two turns of the handle**. The handle's gear has 20 teeth.

What should the maker do with the drum's gear, and why?"""

TRANSFER = '```transfer\n{"concept": "Why the camshaft turns at half speed", "situation": "A music box", "level": "%s", "shared": "Something that must happen once for every two turns of the driver needs a shaft that turns half as fast."}\n```' + """

The drum is the camshaft and the handle is the crank. The pin does the cam lobe's job: once round, one event. So the drum's gear needs 40 teeth, twice the handle's 20.
"""

RECALLED = '```recall\n{"ideas": [{"concept": "The four-stroke cycle", "level": "solid", "note": "All four strokes, in the right order."}, {"concept": "Why the camshaft turns at half speed", "level": "partial", "note": "You had half speed, but not why: each valve opens once per cycle."}]}\n```' + """

Nice recall on the cycle. The one gap: the cam turns at half speed **because** each valve must open once per cycle, and a cycle takes two crank turns.

Try that one again: why can't the camshaft turn as fast as the crank?"""


def start_block(start):
    """The lesson's teaching block, saying where it starts after the questions before it."""
    return TEACH % ('steps', 'new" , "start": "' + start)


COMPLETE = '\n\n```complete\n{"task": "The crank turns 600 times. How often does each intake valve open?", "steps": ["One four-stroke cycle takes two crank turns.", "So 600 crank turns are ___ cycles.", "Each intake valve opens once in every cycle, so it opens as many times as there are cycles."], "answers": ["300", "three hundred"], "why": "600 ÷ 2 = 300: one cycle for every two crank turns."}\n```'

PROBLEM = '\n\n```problem\n{"task": "The crank turns 900 times. How many times does each exhaust valve open?"}\n```'


def step_marking(last):
    """A step check's marking: the first step that multiplies by two is wrong, 450 solves it."""
    steps = [l for l in last.split('\n')[1:] if l.strip()]
    for i, step in enumerate(steps):
        if '1800' in step or '× 2' in step or '* 2' in step or 'x 2' in step or 'times 2' in step:
            block = {"concept": "Why the camshaft turns at half speed", "first_wrong": i + 1,
                     "why": "Each cycle takes two crank turns, so the turns are divided by two to get cycles, not multiplied.",
                     "next": "How many cycles are 900 crank turns?", "solved": False}
            return ("Good start: the first step holds. Look again at step %d." % (i + 1)
                    + "\n\n```stepcheck\n" + json.dumps(block) + "\n```" + TEACH % ('steps', 'partly'))
    if any('450' in s for s in steps):
        block = {"concept": "Why the camshaft turns at half speed", "solved": True}
        return ("Every step holds: **450** openings, one per cycle."
                + "\n\n```stepcheck\n" + json.dumps(block) + "\n```" + TEACH % ('steps', 'understood'))
    block = {"concept": "Why the camshaft turns at half speed",
             "next": "Now: how many times does an exhaust valve open in each cycle?", "solved": False}
    return ("So far so good." + "\n\n```stepcheck\n" + json.dumps(block) + "\n```"
            + TEACH % ('steps', 'partly'))


PAGES = [
    ("Four-stroke engine - an engineering reference", "https://example.org/four-stroke"),
    ("Camshaft: function and drive", "https://example.org/camshaft"),
    ("Valve timing in four-stroke engines (course notes)", "https://example.edu/valve-timing"),
]

PAPER = """# Why the camshaft turns at half crankshaft speed

## Abstract

In every four-stroke engine the camshaft turns once for every two turns of the crankshaft. This review explains where that 2:1 ratio comes from, how it is enforced by the timing drive, and what goes wrong when it is lost.

## Background

A four-stroke engine completes one working cycle in four piston strokes: intake, compression, power and exhaust [1]. Each stroke is one trip of the piston along the cylinder, and two strokes make one full turn of the crankshaft, so a whole cycle takes two crankshaft turns, or 720 degrees [1].

The camshaft is a shaft with one egg-shaped lobe for each valve. As the shaft turns, a lobe pushes its valve open and a spring closes it again once the lobe has passed [2].

## Findings

Each valve must open exactly once in a cycle: the intake valve during the intake stroke and the exhaust valve during the exhaust stroke [3]. Because one cycle takes two crankshaft turns, a shaft that opens each valve once per cycle has to turn once in that time, which is half the crankshaft's speed [2][3].

The ratio is fixed mechanically by the timing drive. The camshaft sprocket has twice as many teeth as the crankshaft sprocket, and a chain, a toothed belt or gears join them, so the two shafts cannot drift apart [2].%s

## What is uncertain or debated

Nothing about the 2:1 ratio is in doubt for four-stroke engines. A common misconception is that the camshaft turns at crankshaft speed; that would open every valve twice in a cycle, including once during compression [3]. Two-stroke engines are different and most have no camshaft at all [1].

## Key ideas for teaching

1. The four-stroke cycle takes two crankshaft turns (builds on: what a stroke is).
2. Each valve opens once per cycle (builds on idea 1).
3. So the camshaft turns once per two crank turns (builds on ideas 1 and 2).
4. The timing drive's 2:1 tooth count enforces it (builds on idea 3).

```sources
%s
```"""

# The first draft rests one paragraph on a source no search returned.
PAPER_FLAWS = """

If the chain or belt slips by even one tooth the valves open at the wrong moment, and in many engines a valve can then be struck by a rising piston, which bends the valve and can wreck the engine within a single turn of the crankshaft, so the drive is replaced on a schedule [4]."""
PAPER_FIXED = """

If the chain or belt slips, the valves open at the wrong moment and, in many engines, a valve can be struck by a rising piston, so the drive is replaced on a schedule [2]."""


def sources(extra):
    out = [{"n": i + 1, "title": t, "url": u} for i, (t, u) in enumerate(PAGES)]
    if extra:
        out.append({"n": 4, "title": "Timing belt failures", "url": "https://made-up.example.com/belts"})
    return json.dumps(out)


REVIEW_BACK = '```review\n{"accuracy": 4, "sources": 3, "clarity": 4, "verdict": "revise", "issues": [{"place": "Findings, last paragraph", "problem": "The claim about a slipped belt rests on a page the search never returned.", "fix": "Support it from a page the search returned, or cut it."}], "summary": "Accurate and well ordered, but one source cannot be traced."}\n```'
REVIEW_PASS = '```review\n{"accuracy": 5, "sources": 4, "clarity": 5, "verdict": "pass", "issues": [], "summary": "Every claim is tied to a page the search returned, and the order suits teaching."}\n```'

PAPER_LESSON = """Your paper is ready, so let's learn from it.

One **cycle** of a four-stroke engine is four strokes (intake, compression, power, exhaust), and that takes **two full turns** of the crankshaft, 720 degrees [1].

Each valve only needs to open **once** in that cycle [3]. So the **camshaft**, whose lobes push the valves open, turns once while the crank turns twice: half speed. A sprocket with twice as many teeth makes sure of it [2]."""


def research_reply(body, system):
    """The research agent's paper, or the reviewer's marks."""
    text = ' '.join(c if isinstance(c, str) else ' '.join(x.get('text', '') for x in c)
                    for c in (m['content'] for m in body['messages']))
    if system.startswith("You are the reviewer of Mnemo's research papers"):
        check = text.split('<automatic_check>')[-1]
        return REVIEW_PASS if 'Every cited source is a page the search returned' in check else REVIEW_BACK
    revised = 'A reviewer read your paper and did not pass it.' in text
    clean = revised and 'perpetual' not in text.lower()
    return PAPER % (PAPER_FIXED if clean else PAPER_FLAWS, sources(not clean))


def context_of(body):
    system = body.get('system', '')
    if isinstance(system, list):
        return ' '.join(b.get('text', '') for b in system)
    return system


MOON_LESSON = ("The Moon makes no light of its own: the Sun always lights the half of it "
               "that faces the Sun. As the Moon goes round the Earth, about once a month, we "
               "see more or less of that lit half, so its shape seems to change.")
# A lesson with an 8-bit video the app draws itself (the same film as
# crates/mnemo-app/src/eightbit/thunder.film).
THUNDER = """Light reaches you almost at once, but sound takes about three seconds for every kilometre. Lightning makes both at the same moment, so the further away it is, the later you hear it.

If you count nine seconds between the flash and the thunder, how far away was it?

```video
subject: Physics
title: Why is thunder late?
part: Which comes first?
land = ground green at 160,166
storm = cloud grey "Storm" at 74,48 size 30
flash = bolt yellow at 74,118 size 24 hidden
you = person orange "You" at 254,128 size 24
beat: You see a flash of lightning, and only later you hear the thunder.
flash show
flash glow
beat: So it seems that the thunder happens after the lightning.
storm shake
storm emit sky wave to you 4
beat: But both happen at the same moment, in the same place.
flash glow
storm shake
part: A race over 1 km
light = ball yellow "Light" at 44,62 size 15
sound = ball sky "Sound" at 44,124 size 15
end1 = flag red at 290,58 size 17
end2 = flag red at 290,120 size 17
fast = text yellow "0.000003 seconds" at 152,32 size 8 hidden
slow = text sky "3 seconds" at 152,98 size 8 hidden
beat: Light and sound set off from the storm together.
light pulse
sound pulse
beat: Light covers a kilometre in about three millionths of a second.
light to 254,62
sound to 45,124
fast show
beat: Sound needs about three seconds for the same kilometre.
sound to 254,124
slow show
recap: The flash and the bang happen together.
recap: Light arrives almost at once. Sound is far slower.
recap: Count the seconds and divide by 3: that is how many km away it is.
```"""

MOON_SCENE = """title: Why the Moon has phases
sun = sun "Sun" at 32,100 size 18
earth = planet blue "Earth" at 190,100 size 16
moon = moon "Moon" at 250,100 size 10
beat: The Sun always lights the half of the Moon that faces it.
sun glow
sun emit yellow to moon 5
beat: The Moon goes round the Earth about once a month.
moon orbit earth 0.5
beat: From Earth we see a different share of its lit half, so its shape seems to change.
moon orbit earth 0.5
arrow earth moon "we look"
"""


# A lesson the way a turn should go: one beat for each sentence, then one question.
HEART_SCENE = """title: How the heart pumps
lungs = cloud sky "Lungs" at 160,34 size 20
right = heart blue "Right side" at 118,104 size 24
left = heart red "Left side" at 202,104 size 24
body = person orange "Body" at 160,172 size 16
beat: Blood that has given up its oxygen comes back into the right side.
body emit blue to right 6
right pulse
beat: The right side squeezes and sends it up to the lungs.
right pulse
right emit blue to lungs 6
beat: There it picks up oxygen and drops into the left side.
lungs glow
lungs emit red to left 6
beat: The left side squeezes hardest, because it pushes blood round the whole body.
left pulse
left emit red to body 8
"""
HEART = ("```scene\n" + HEART_SCENE + "```\n\n"
         "Your heart is two pumps side by side: tired blood comes back into the **right side**. "
         "The right side squeezes and sends it up to the **lungs**. "
         "There it picks up oxygen and drops into the **left side**. "
         "The left side squeezes hardest, because it pushes blood round your whole body.\n\n"
         "Which side do you think has the thicker wall of muscle, and why?"
         '\n\n```teaching\n{"concept": "The heart is two pumps", "approach": "picture", '
         '"learner": "new", "subject": "Biology"}\n```')
MODEL_WORDS = {
    "spider": ("A spider walks on two sets of four legs. While one set pushes, the other swings "
               "forward, so it always has four feet down.\n\nPress Run, then slow it down. "
               "Which legs move together?"),
    "drone": ("A drone stays up because its rotors push air down. Each pair spins the opposite "
              "way, so the body doesn't twist round.\n\nWhat do you think happens if the "
              "thrust is less than its weight? Try the slider."),
    "pendulum": ("A pendulum trades height for speed and back.\n\nWill a longer one swing "
                 "faster or slower? Guess, then move the slider."),
}


def model_reply(name):
    """A 3D model the tutor makes: one of the samples kept with the reader."""
    here = os.path.dirname(os.path.abspath(__file__))
    at = os.path.join(here, "..", "crates", "mnemo-3d", "src", "maker", "samples")
    with open(os.path.join(at, name + ".model"), encoding="utf-8") as f:
        body = f.read().strip()
    return "```model\n" + body + "\n```\n\n" + MODEL_WORDS[name]


HEART_ASIDE = ("A valve is a one-way door made of thin flaps: blood pushes it open one way and "
               "slams it shut if it tries to go back. That shutting is the thump you hear.\n\n"
               "We had got to the left side squeezing. Carry on?")
HEART_CHECK = ("Right, the left side. Pushing further takes more muscle.\n\n```quiz\n"
               + json.dumps({"question": "A hole lets blood leak from the left side into the right. What happens?",
                             "options": [
                                 {"text": "Blood with oxygen goes round the lungs again", "why": "Right: it leaks to the side that feeds the lungs, so some of the work is wasted."},
                                 {"text": "The lungs stop getting any blood", "why": "The right side still pumps to the lungs, with even more blood than before."},
                                 {"text": "Nothing changes, the sides are the same", "why": "They hold different blood: one is full of oxygen, the other is not."}],
                             "answer": 0})
               + '\n```\n\n```teaching\n{"concept": "The heart is two pumps", "approach": "picture", '
               '"learner": "understood", "subject": "Biology"}\n```')


def call_reply(last):
    """A reply on a live call: words first, then the picture, then more words. None for
    anything the ordinary replies cover."""
    if 'video' in last:
        # The tutor only orders the video; the app has it written by another request.
        return ("Good idea, I'll make you a video.\n\n```video\norder: Physics. Why thunder is late: "
                "light reaches us almost at once, sound takes three seconds for every kilometre. "
                "They count the seconds between the flash and the thunder.\n```\n\n"
                "While it's being made, let's carry on. You count six seconds after a flash. "
                "How far away is the storm?")
    if 'moon' in last:
        return ("It's all about sunlight. The Moon makes none of its own.\n\n```scene\n" + MOON_SCENE
                + "\n```\n\nThe Sun always lights the half of the Moon that faces it. As the Moon goes "
                "round us, we see more or less of that half. Where would the Moon be when we see "
                "none of it?" + '\n\n```teaching\n{"concept": "Phases of the Moon", "approach": '
                '"picture", "learner": "new", "subject": "Physics"}\n```')
    if 'kilomet' in last:
        return "Exactly right. Six seconds is two kilometres, because sound needs three for each one."
    if 'why is' in last and 'sound' in last:
        return ("Because sound has to push the air along. Light doesn't need the air at all. "
                "Shall we go on with the video?")
    return None


def chat_reply(body, system=''):
    """The chat reply: a lesson first; another way when the learner is lost; a check when they get it."""
    last = said(body['messages'][-1]['content'])
    if last.startswith(REDO_START):
        # A draft the orchestrator sent back: the rewrite answers the learner's own message.
        asked = [said(m['content']) for m in body['messages'][:-1] if m.get('role') == 'user']
        if asked and 'octane' in asked[-1].lower():
            return OCTANE_RIGHT + TEACH % ('contrast', 'new')
        body = dict(body, messages=body['messages'][:-2])
        last = asked[-1] if asked else ''
    content = body['messages'][-1]['content']
    if (isinstance(content, list) and any(x.get('type') == 'image' for x in content)
            and 'their own drawing over the picture' in context_of(body)):
        return ("You circled that part. It pushes the blood on to the next place in the loop. "
                "Follow the dots out of it: where do they go?")
    if isinstance(content, list) and any(x.get('type') == 'image' for x in content):
        # A photo of a problem: say what it shows, then ask for the first step.
        size = sum(len(x['source']['data']) for x in content if x.get('type') == 'image')
        return (f"I can see your photo ({size} characters of {content[0]['source']['media_type']}). "
                "It reads: *Solve 2x + 6 = 14.* Before I say anything more, what would you do "
                "first to get x on its own?")
    if last.startswith('Write the video for this lesson and nothing else'):
        # A video ordered on a call, in a request of its own: only the block.
        time.sleep(VIDEO_SECS)
        return '```video' + THUNDER.split('```video')[1].split('```')[0] + '```'
    if 'on a live call with you' in context_of(body):
        spoken = call_reply(last.lower())
        if spoken:
            return spoken
    if 'how do i say' in last.lower():
        say = {"phrase": "¿Dónde está la estación?", "meaning": "Where is the station?",
               "sounds": "DON-day ess-TAH lah ess-tah-SYON"}
        return ("Here it is. Say it aloud and Mnemo will mark each word.\n\n```say\n"
                + json.dumps(say, ensure_ascii=False) + "\n```")
    if 'parabola' in last.lower():
        plot = {"title": "Moving a parabola up and down",
                "functions": [{"y": "x^2 + c", "label": "y = x² + c"}, {"y": "x^2", "label": "y = x²"}],
                "x": [-4, 4], "points": [{"x": 0, "y": "c", "label": "vertex"}],
                "sliders": [{"name": "c", "min": -3, "max": 3, "value": 1}]}
        return ("Adding a number to x² lifts the whole curve by that much: every point moves "
                "up by **c**. Before you drag the slider, predict: where will the vertex be "
                "when c = -2?\n\n```plot\n" + json.dumps(plot) + "\n```")
    for name in MODEL_WORDS:
        if name in last.lower():
            return model_reply(name)
    if 'heart' in last.lower():
        return HEART
    if 'valve' in last.lower() and any('heart' in said(m['content']).lower() for m in body['messages'][:-1]):
        return HEART_ASIDE
    if 'left side' in last.lower() or 'the left' in last.lower():
        return HEART_CHECK
    if 'octane' in last.lower():
        return OCTANE_WRONG + TEACH % ('analogy', 'new')
    if 'thunder' in last.lower():
        # A lesson with an 8-bit video (```video holding a film, not JSON).
        return THUNDER + TEACH.replace('Why the camshaft turns at half speed', 'Why thunder is late') % ('steps', 'new')
    if 'moon' in last.lower():
        # Any explanation carries a scene the tutor draws itself (```scene).
        return (MOON_LESSON + "\n\n```scene\n" + MOON_SCENE + "\n```\n\n"
                "Where would the Moon have to be for us to see none of its lit half?"
                + '\n\n```teaching\n{"concept": "Phases of the Moon", "approach": "picture", '
                '"learner": "new", "subject": "Physics"}\n```')
    if last.startswith('Make me 3 more memory cards like this one'):
        # More cards like one of the learner's own, for the pack it names.
        pack = re.search(r'for my “(.+?)” pack', last)
        cards = {"concept": "", "topic": "", "pack": pack.group(1) if pack else "",
                 "cards": [{"front": "More like yours: question %d?" % n,
                            "back": "Answer %d" % n, "hint": "Cue %d" % n} for n in (1, 2, 3)]}
        return ("Here are three more in the same vein.\n\n```cards\n" + json.dumps(cards)
                + "\n```")
    last = last.lower()
    # A ready-to-move-on check: one unaided check per reply, then the verdict.
    ctx = context_of(body)
    if 'ready check for the study-plan lesson' in ctx and 'is over' in ctx:
        right = re.search(r'is over: (\d) of 3', ctx)
        n = right.group(1) if right else '?'
        if n == '3':
            return "That's 3 of 3 without help: you're ready to move on to the next lesson."
        return f"That's {n} of 3 without help. Not yet: go over why the cam turns at half speed, then try the check again later."
    # A roleplay: in character, then notes once the learner ends it.
    if 'The learner has ended the roleplay' in ctx:
        return ("Nice work staying in the scene. **Went well:** you ordered without switching "
                "to English.\n\n**To fix:**\n1. You said “Quiero un café con leche, por "
                "favor, gracias tú.” Better: “Un café con leche, por favor.” (one thank-you is "
                "enough, and *tú* sounds odd there).\n2. You said “¿Cuánto es costar?” Better: "
                "“¿Cuánto es?” or “¿Cuánto cuesta?” (*costar* is conjugated).\n\n**Next:** "
                "practise asking prices with *cuesta* and *cuestan*.")
    if 'This chat is a roleplay' in ctx:
        if last.startswith("let's do a roleplay"):
            return "¡Buenos días! Bienvenido al Café Central. ¿Qué le pongo?"
        return "Muy bien. Son dos euros con cincuenta. ¿Algo más?"
    # A course placement: one check per plan lesson, in order, then where to start.
    if 'placement for the study plan' in ctx and 'is over' in ctx:
        known = re.search(r'is over: (\d+) of (\d+)', ctx)
        n = known.group(1) if known else '?'
        return (f"That's {n} lessons you know already, so the plan skips them. It now starts "
                "with the first lesson you missed: shall we start it?")
    if 'placement for the study plan' in ctx:
        lesson = re.search(r'on the lesson "(.+?)"', ctx)
        title = lesson.group(1) if lesson else 'this lesson'
        if last.startswith('placement for my study plan'):
            lead = "Let's see what you know already. First check, on " + title + "."
        else:
            lead = ('Right.' if '“50”' in last else 'Not quite: it turns at half speed.') + \
                ' Next, on ' + title + '.'
        return lead + QUIZ
    if 'ready-to-move-on check for the study-plan lesson' in ctx:
        if last.startswith('ready check for my study plan'):
            lead = 'Here is your first check.'
        else:
            lead = 'Right.' if '“50”' in last else 'Not quite: it turns at half speed.'
        return lead + QUIZ
    if 'The learner added their own sources' in context_of(body) and 'overlap' in last:
        return ("Your notes put it simply: around the top of the exhaust stroke, both valves "
                "are open together for a few degrees [Valve timing.pdf, p. 2]. That is because "
                "the intake valve opens just before top dead centre [Valve timing.pdf, p. 1], "
                "while the exhaust valve hasn't quite closed." + QUIZ + TEACH % ('steps', 'new'))
    if last.startswith('make a spoken recap of this lesson'):
        recap = {"title": "Why the camshaft turns at half speed", "lines": [
            {"who": "A", "text": "So, Sam, the crank turns twice in one cycle. How often does each valve open?"},
            {"who": "B", "text": "Twice? Once per turn of the crank."},
            {"who": "A", "text": "That's the usual slip. A valve opens once per cycle, and a cycle is two crank turns."},
            {"who": "B", "text": "So the camshaft only needs to turn once while the crank turns twice. Half speed."},
            {"who": "A", "text": "Exactly. The one thing to remember: one cam turn, two crank turns."}]}
        return "Here's a short recap to listen to.\n\n```recap\n" + json.dumps(recap) + "\n```"
    if last.startswith('i ran this in the playground'):
        return ("It printed the squares because `map` makes a new array, calling your arrow "
                "function once per number. Try changing `n * n` to `n * 2` and predict the "
                "output before you run it.")
    if 'loops in javascript' in last:
        return ("A `for` loop repeats a block while its condition holds. Predict what this "
                "prints, then press Run:\n\n```playground\nlet total = 0;\nfor (let i = 1; "
                "i <= 4; i++) {\n  total += i;\n  console.log(i, total);\n}\ntotal\n```")
    if last.startswith('plan my study:'):
        return ("Here's how I'd split it: how the engine breathes first, then what times it, "
                "then what keeps it running smoothly.\n\n```plan\n- The four-stroke cycle\n"
                "- Why the camshaft turns at half speed\n- Valve timing and overlap\n"
                "- The firing order of four cylinders\n```")
    if last.startswith('make a study guide of this chat'):
        return ("## Glossary\n\n- **Crankshaft**: turns the pistons' up-and-down into turning.\n"
                "- **Camshaft**: a shaft with lobes that push the valves open.\n"
                "- **Four-stroke cycle**: intake, compression, power, exhaust.\n\n"
                "## Key ideas\n\n1. **The four-stroke cycle**: each cylinder breathes in, "
                "squeezes, burns and breathes out, over two turns of the crank.\n"
                "2. **Why the camshaft turns at half speed**: each valve opens once per cycle, "
                "and a cycle takes two crank turns.\n\n"
                "## Questions\n\n1. Name the four strokes in order.\n"
                "2. Why does the camshaft turn once for every two turns of the crank?\n\n"
                "## Answers\n\n1. Intake, compression, power, exhaust.\n"
                "2. Each valve opens once per cycle, and a cycle takes two crank turns.")
    if last.startswith('this looks wrong to me'):
        return ("Good catch to question it. Checking step by step: the crank turns twice per "
                "cycle and each valve opens once, so the camshaft turns once per cycle, at half "
                "crank speed. That part stands; what I left out is why: each valve opens once "
                "per cycle." + TEACH % ('steps', 'partly'))
    if 'Guide me is on' in context_of(body) and not last.startswith(('my answer', 'filled in', 'my order', 'my steps')):
        return ("Let's work it out together. How many times does each valve need to open in "
                "one cycle, and how many crank turns does a cycle take? Have a go at those two "
                "first." + TEACH % ('questions', 'new'))
    if last.startswith('i keep missing this in my reviews'):
        return ("Let's come at it from a different side this time, with a story instead of "
                "the rule." + QUIZ + TEACH % ('story', 'new'))
    if last.startswith('let me predict'):
        return ("Before you watch, a guess: as the cam's lobe comes round to the follower, "
                "what happens to the valve, and when does it close again?"
                + "\n\n```animation\ncam-valve predict\n```\n" + TEACH % ('picture', 'new'))
    if last.startswith('i think the valve'):
        return ("You got the main thing: the lobe pushes the valve open. It closes again as the "
                "lobe passes, pulled shut by its spring. Watch the spring in the animation above."
                + TEACH % ('picture', 'understood'))
    # Before a lesson: the app says when a deeper lesson opens a chat. The mock asks its two
    # questions unless Engineering already has ideas recorded, then pitches the lesson.
    opens = system.split('This message opens a new chat at', 1)
    recorded = opens[1].split(')', 1)[0] if len(opens) > 1 else None
    if recorded is not None and 'Engineering' not in recorded \
            and 'four-stroke' not in last and 'photosynthesis' not in last:
        return DIAGNOSE
    if last.startswith('before we start:'):
        known = ('“twice”' in last) + ('“bumps on a turning shaft”' in last)
        if known == 2:
            return AHEAD + QUIZ + start_block('ahead')
        if known == 1:
            return GAPS + QUIZ + start_block('gaps')
        return BASICS + QUIZ + start_block('basics')
    if last.startswith('skip the questions'):
        return BASICS + QUIZ + start_block('basics')
    if 'Research paper for this chat (written by' in context_of(body) and len(body['messages']) == 1:
        return PAPER_LESSON + QUIZ + TEACH % ('steps', 'new')
    if 'to work out step by step' in last:
        return ("Here's one to work out in your own steps." + PROBLEM
                + TEACH % ('steps', 'new'))
    if last.startswith('my steps'):
        return step_marking(last)
    if last.startswith('fill in') or 'blank' in last:
        return ("Let's see if you can recall it without options." + BLANK
                + TEACH % ('questions', 'new'))
    if 'in order' in last and not last.startswith('my order:'):
        return ("Let's see how the strokes connect." + ORDER
                + TEACH % ('steps', 'new'))
    if last.startswith('my order:'):
        # A hinted answer ends " · first step given".
        if last.split(' · ')[0] == 'my order: intake → compression → power → exhaust':
            return "Exactly right: in, squeeze, bang, out." + TEACH % ('steps', 'understood')
        return ("Close. Compression has to come before power: the spark only gives a big push when the mixture is squeezed tight first." + TEACH % ('steps', 'partly'))
    if last.startswith('show me it moving'):
        return ("Here is the cam and valve moving: watch the lobe as it comes round."
                + "\n\n```animation\ncam-valve\n```\n" + TEACH % ('picture', 'new'))
    if 'complete' in last and 'solution' in last:
        return ("You've seen the worked example; now finish this one." + COMPLETE
                + TEACH % ('steps', 'new'))
    if last.startswith('filled in:') and '300' in last:
        return "Right: **300**. One opening per cycle, and you carried it through." + TEACH % ('steps', 'understood')
    if last.startswith('filled in:'):
        if "don't know" in last:
            return "No problem: it's **half**. Think \"two crank turns, one cam turn\"." + TEACH % ('questions', 'partly')
        if 'half' in last or '0.5' in last or '1/2' in last or 'hafl' in last:
            return "Exactly: **half**, and you produced it from memory." + TEACH % ('questions', 'understood')
        return "Not quite: it's **half**. The cam only needs to open each valve once per four-stroke cycle, which takes two crank turns." + TEACH % ('questions', 'confused')
    if last.startswith('show me the code'):
        return ("Here is the crank-to-cam ratio in code:\n\n```rust\n"
                "// The camshaft turns once for every two crank turns.\n"
                "fn cam_turns(crank_turns: u32) -> f32 {\n"
                "    let ratio: f32 = 0.5;\n"
                "    crank_turns as f32 * ratio\n"
                "}\n\n"
                "fn main() {\n"
                "    println!(\"{}\", cam_turns(100));\n"
                "}\n```\n\nRun it and it prints 50.")
    if last.startswith('new situation'):
        return SITUATION + TEACH % ('questions', 'new')
    if any(isinstance(m['content'], str) and m['content'].startswith('New situation') for m in body['messages'][:-1]) \
            and '```transfer' not in json.dumps(body['messages']):
        # The cue ladder, then the grading: "half" is the idea, used right.
        if last.startswith('give me a hint'):
            return ("Something you've already learnt helps here. Look at how often each thing has to "
                    "happen: once for every how many turns of the handle?" + TEACH % ('questions', 'partly'))
        if last.startswith('another hint'):
            return ("Think of the camshaft at half speed. What plays its part in the music box?"
                    + TEACH % ('questions', 'partly'))
        level = 'solid' if 'half' in last else 'not_yet'
        return (TRANSFER % level) + TEACH % ('two_cases', 'understood' if level == 'solid' else 'partly')
    if last.startswith('mixed practice'):
        return "Let's mix it up. First one:" + QUIZ + TEACH % ('questions', 'new')
    if last.startswith('wrap up'):
        return WRAP_ASK + TEACH % ('questions', 'new')
    earlier = [m for m in body['messages'][:-1] if m.get('role') == 'user']
    prev = earlier[-1]['content'] if earlier else ''
    if isinstance(prev, str) and prev.lower().startswith('wrap up'):
        return RECALLED + TEACH % ('steps', 'partly')
    if "don't get it" in last or 'another way' in last:
        return SONG + TEACH % ('song', 'confused')
    if last.startswith('give me a hint'):
        return HINT1 + TEACH % ('questions', 'partly')
    if last.startswith('another hint'):
        return HINT2 + TEACH % ('questions', 'partly')
    if last.startswith('show me the answer') or last.startswith("i can't start"):
        return WORKED + TEACH % ('steps', 'confused')
    if last.startswith('my try:'):
        return ("You saw that it has to do with the cycle, which is the right place to "
                "start. Step 2 is where it slips: count cycles, not crank turns.\n\n"
                + WORKED + TEACH % ('steps', 'partly'))
    if last.startswith('refresher'):
        return RECALL + TEACH % ('questions', 'new')
    if last.startswith('teaching it back') and 'crank drives the cam' in last:
        return SOLID + TEACH % ('questions', 'understood')
    if last.startswith('teaching it back'):
        return FEEDBACK + TAUGHT + TEACH % ('picture', 'partly')
    if last.startswith('my answer:'):
        if "don't know" in last:
            return ("Good call saying so. Fresh angle: the cam opens each valve once per "
                    "cycle, and a cycle takes two crank turns, so 100 crank turns give **50** "
                    "cam turns." + TEACH % ('analogy', 'partly'))
        if '“50”' in last and 'guessing' in last:
            return LUCKY + TEACH % ('steps', 'partly')
        if 'sure' in last and '“50”' not in last:
            return CONFIDENT + TEACH % ('contrast', 'confused')
        if '“50”' in last and 'ruled out' in last:
            return RIGHT + TEACH % ('analogy', 'partly')
        if '“50”' in last:
            return RIGHT + TEACH % ('analogy', 'understood')
        return MISCONCEPTION + TEACH % ('story', 'confused')
    # The learner's own answer to a refresher's recall question: graded from memory.
    if isinstance(prev, str) and prev.lower().startswith('refresher'):
        if '300' in last:
            return RECALL_RIGHT + TEACH % ('questions', 'understood')
        return RECALL_PART + TEACH % ('steps', 'partly')
    if 'four-stroke' in last or 'four strokes' in last:
        return CYCLE % ('confused' if 'lost' in last else 'new')
    if 'get it now' in last:
        return GOT_IT + TEACH % ('questions', 'understood')
    if 'photosynthesis' in last or 'plants' in last:
        return PLANTS
    return REPLY + QUIZ + TEACH % ('analogy', 'new')


OCTANE_WRONG = """A higher **octane** number means the petrol holds more energy, so any engine makes more power with it.

Think of it as a stronger coffee: the same cup, more kick."""

OCTANE_RIGHT = """A higher **octane** number means the petrol resists **knock**: it can be squeezed harder before it goes off on its own.

It does not hold more energy. Only an engine built to squeeze harder (high compression, or a turbo) gains from it; in an ordinary engine it changes nothing.

Why might a sports car's handbook ask for 98 octane while a small city car is happy with 95?"""

REDO_START = 'The orchestrator checked the draft reply above'


def said(content):
    return content if isinstance(content, str) else ' '.join(x.get('text', '') for x in content)


def team_reply(body):
    """The orchestrator: who answers a message (route), and whether a draft stands (check)."""
    ask = said(body['messages'][-1]['content'])
    message = ask.split('<learner_message>')[-1].split('</learner_message>')[0].strip().lower()
    if ask.startswith('<task>route</task>'):
        if any(w in message for w in ('quick check', 'test me', 'quiz')):
            to, why = 'examiner', 'They asked to be tested.'
        elif 'cards' in message:
            to, why = 'cards', 'They asked for memory cards.'
        elif message.startswith(('my answer', 'filled in', 'my order', 'my try', 'teaching it back')) or 'hint' in message:
            to, why = 'coach', 'This is their own work to respond to.'
        else:
            to, why = 'tutor', 'A question about how something works.'
        return '```route\n' + json.dumps({"to": to, "why": why}) + '\n```'
    draft = ask.split('<draft', 1)[-1]
    if 'stubborn' in message:
        return '```check\n{"verdict": "redo", "issues": ["Still not right: the example does not fit the question. Use a different example."]}\n```'
    if 'holds more energy' in draft:
        return ('```check\n{"verdict": "redo", "to": "tutor", "issues": ["It says higher octane petrol holds '
                'more energy. Octane measures resistance to knock, not energy: correct that, and say which '
                'engines gain from it."]}\n```')
    return '```check\n{"verdict": "ok"}\n```'


def verify_reply(body):
    """A check answered without its key. MOCK_WRONG (words from a question) makes the
    mock answer that one wrongly, to show a check being taken out."""
    text = body['messages'][-1]['content']
    if not isinstance(text, str):
        text = ' '.join(x.get('text', '') for x in text)
    wrong = os.environ.get('MOCK_WRONG', '')
    if wrong and wrong.lower() in text.lower():
        return 'ANSWER: A'
    for line in text.splitlines():
        if len(line) > 3 and line[1:3] == '. ' and line[3:].strip() in ('50', '60', 'Power'):
            return 'ANSWER: ' + line[0]
    if '600' in text:
        return 'ANSWER: 300'
    return 'ANSWER: half'


def reply_for(body):
    """The chat reply, or a grade when the app asks Claude to mark a walk answer."""
    system = body.get('system', '')
    if isinstance(system, list):
        system = ' '.join(b.get('text', '') for b in system)
    if system.startswith(('You are the research agent of Mnemo', "You are the reviewer of Mnemo's research papers")):
        return research_reply(body, system)
    if system.startswith('You are the orchestrator of Mnemo'):
        return team_reply(body)
    if 'You answer one quiz question from a tutoring app.' in system:
        return verify_reply(body)
    if 'You mark one answer on a memory palace walk.' not in system:
        return chat_reply(body, system)
    text = ' '.join(c if isinstance(c, str) else ' '.join(x.get('text', '') for x in c)
                    for c in (m['content'] for m in body['messages']))
    answer = text.split('<answer>')[-1].split('</answer>')[0].lower()
    if 'no idea' in answer:
        return "GRADE: missed\nWHY: That isn't it yet; this object stands for the idea in the lesson, have another look."
    if 'lobe' in answer:
        return "GRADE: half\nWHY: You named the lobe, but not that it pushes the valve open as the shaft turns."
    return "GRADE: remembered\nWHY: Yes, that's the key point, well done."


class H(BaseHTTPRequestHandler):
    def log(self, body=None):
        with open(sys.argv[2], 'a') as log:
            log.write(json.dumps({"method": self.command, "path": self.path,
                                  "headers": dict(self.headers), "body": body}) + "\n")

    def json(self, code, value):
        data = json.dumps(value).encode()
        self.send_response(code); self.send_header('content-type', 'application/json')
        self.send_header('content-length', str(len(data))); self.end_headers()
        self.wfile.write(data)

    def video_key_ok(self):
        if self.headers.get('x-goog-api-key') == GEMINI_KEY:
            return True
        self.json(400, {"error": {"code": 400, "message": "API key not valid. Please pass a valid API key.", "status": "INVALID_ARGUMENT"}})
        return False

    def local_key_ok(self):
        """MOCK_LOCAL_KEY=k: the local AI side wants `Authorization: Bearer k`."""
        want = os.environ.get('MOCK_LOCAL_KEY')
        if want and self.headers.get('authorization') != f'Bearer {want}':
            self.json(401, {"error": {"message": "Invalid API key"}})
            return False
        return True

    def do_GET(self):
        self.log()
        if self.path == '/v1/models':
            # The local AI's list of models (OpenAI shape).
            if not self.local_key_ok():
                return
            self.json(200, {"object": "list", "data": [{"id": "qwen3:8b", "object": "model"},
                                                       {"id": "llama3.2", "object": "model"}]})
            return
        if not self.video_key_ok():
            return
        path = self.path.split('?')[0]
        if path.startswith('/v1beta/files/'):
            data = make_clip()
            self.send_response(200); self.send_header('content-type', 'video/mp4')
            self.send_header('content-length', str(len(data))); self.end_headers()
            self.wfile.write(data)
            return
        job_id = path.rsplit('/', 1)[-1]
        job = JOBS.get(job_id)
        if not path.startswith('/v1beta/interactions/') or job is None:
            self.json(404, {"error": {"code": 404, "message": "No such interaction.", "status": "NOT_FOUND"}})
            return
        job['polls'] += 1
        if FLAKY_POLLS and not job.get('flaked'):
            job['flaked'] = True
            self.json(503, {"error": {"code": 503, "message": "The model is overloaded. Please try again later.", "status": "UNAVAILABLE"}})
            return
        it = {"id": job_id, "model": "gemini-omni-1.2-flash", "status": "in_progress",
              "steps": [{"type": "user_input", "content": [{"type": "text", "text": job['prompt']}]}]}
        if job.get('cancelled'):
            it["status"] = "cancelled"
        elif job['polls'] >= POLLS:
            if job['blocked']:
                it["status"] = "failed"
                it["errors"] = [{"code": "SAFETY", "message": "The prompt was blocked by the mock safety policy."}]
            else:
                it["status"] = "completed"
                n = int(job_id[3:])
                if n % 2:
                    video = {"type": "video", "mime_type": "video/mp4",
                             "data": base64.b64encode(make_clip()).decode()}
                else:
                    port = self.server.server_address[1]
                    video = {"type": "video", "mime_type": "video/mp4",
                             "uri": f"http://127.0.0.1:{port}/v1beta/files/{job_id}?alt=media"}
                it["steps"].append({"type": "model_output", "content": [video]})
                it["usage"] = {"total_output_tokens": 5000}
        self.json(200, it)

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers['content-length'])))
        self.log(body)
        if self.path.startswith('/v1beta/'):
            if not self.video_key_ok():
                return
            if self.path.startswith('/v1beta/interactions/') and self.path.endswith('/cancel'):
                job_id = self.path.split('/')[3]
                job = JOBS.get(job_id)
                if job is None:
                    self.json(404, {"error": {"code": 404, "message": "No such interaction.", "status": "NOT_FOUND"}})
                elif job['polls'] >= POLLS and not job.get('cancelled'):
                    self.json(400, {"error": {"code": 400, "message": "Only running interactions can be cancelled.", "status": "FAILED_PRECONDITION"}})
                else:
                    job['cancelled'] = True
                    self.json(200, {"id": job_id, "status": "cancelled"})
                return
            if self.path != '/v1beta/interactions' or body.get('model') != 'gemini-omni-1.2-flash':
                self.json(404, {"error": {"code": 404, "message": f"Not offered: {self.path} {body.get('model')}", "status": "NOT_FOUND"}})
                return
            if FLAKY['starts'] > 0:
                FLAKY['starts'] -= 1
                data = json.dumps({"error": {"code": 429, "message": "Resource has been exhausted (e.g. check quota).", "status": "RESOURCE_EXHAUSTED"}}).encode()
                self.send_response(429); self.send_header('content-type', 'application/json')
                self.send_header('retry-after', '3'); self.send_header('content-length', str(len(data))); self.end_headers()
                self.wfile.write(data)
                return
            # Input is the prompt, or (with a reference still) a list of text and image items.
            items = body['input'] if isinstance(body['input'], list) else [{"type": "text", "text": body['input']}]
            prompt = ' '.join(i.get('text', '') for i in items if i.get('type') == 'text')
            images = [i for i in items if i.get('type') == 'image']
            if images and os.environ.get('MOCK_NO_REFERENCE'):
                self.json(400, {"error": {"code": 400, "message": "Reference images are not supported for this model.", "status": "INVALID_ARGUMENT"}})
                return
            job_id = f"int{len(JOBS) + 1}"
            JOBS[job_id] = {"polls": 0, "blocked": 'BLOCKME' in prompt, "prompt": prompt}
            self.json(200, {"id": job_id, "model": body['model'], "status": "queued"})
            return
        if self.path == '/v1/chat/completions':
            # The local AI: the OpenAI chat API. The same replies as Claude's side.
            if not self.local_key_ok():
                return
            if body.get('model') not in ('llama3.2', 'qwen3:8b'):
                self.json(404, {"error": {"message": f"model '{body.get('model')}' not found"}})
                return
            if LOCAL_BUSY['left'] > 0:
                LOCAL_BUSY['left'] -= 1
                self.json(503, {"error": "Loading model"})
                return
            turns = body['messages']
            system = turns[0]['content'] if turns and turns[0].get('role') == 'system' else ''
            words = reply_for({"system": system, "messages": [m for m in turns if m.get('role') != 'system']}).split(' ')
            self.send_response(200)
            self.send_header('content-type', 'text/event-stream'); self.end_headers()
            def chunk(delta, finish=None):
                d = {"id": "chatcmpl-1", "object": "chat.completion.chunk", "model": body['model'],
                     "choices": [{"index": 0, "delta": delta, "finish_reason": finish}]}
                self.wfile.write(f"data: {json.dumps(d)}\n\n".encode()); self.wfile.flush()
            chunk({"role": "assistant", "content": ""})
            if body['model'] == 'qwen3:8b':
                steps = max(1, int(THINK_SECS / 0.2))
                for _ in range(steps):
                    chunk({"reasoning_content": "Let me think. "})
                    time.sleep(0.2)
            else:
                time.sleep(THINK_SECS)
            for i in range(0, len(words), 3):
                chunk({"content": ' '.join(words[i:i+3]) + (' ' if i+3 < len(words) else '')})
                time.sleep(0.05)
            chunk({}, "stop")
            if (body.get('stream_options') or {}).get('include_usage'):
                d = {"id": "chatcmpl-1", "object": "chat.completion.chunk", "model": body['model'], "choices": [],
                     "usage": {"prompt_tokens": len(json.dumps(turns)) // 4,
                               "completion_tokens": int(len(words) * 1.3)}}
                self.wfile.write(f"data: {json.dumps(d)}\n\n".encode())
            self.wfile.write(b"data: [DONE]\n\n"); self.wfile.flush()
            return
        if self.headers.get('x-api-key') != 'sk-ant-test-key-1234':
            self.send_response(401); self.send_header('content-type','application/json'); self.end_headers()
            self.wfile.write(b'{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}')
            return
        if BUSY['left'] > 0:
            # MOCK_CLAUDE_BUSY=N: the first N message requests find Claude overloaded.
            BUSY['left'] -= 1
            data = b'{"type":"error","error":{"type":"overloaded_error","message":"Overloaded"}}'
            self.send_response(529); self.send_header('content-type', 'application/json')
            self.send_header('content-length', str(len(data))); self.end_headers()
            self.wfile.write(data)
            return
        self.send_response(200)
        self.send_header('content-type', 'text/event-stream'); self.end_headers()
        def ev(d):
            self.wfile.write(f"event: {d['type']}\ndata: {json.dumps(d)}\n\n".encode()); self.wfile.flush()
        # Only the first system block is marked for caching; the context after it changes.
        system = body.get('system', '')
        system_text = json.dumps(system[0] if isinstance(system, list) and system else system)
        seen = system_text in CACHED
        CACHED.add(system_text)
        usage = {"input_tokens": len(json.dumps(body.get('messages', []))) // 4,
                 "cache_creation_input_tokens": 0 if seen else len(system_text) // 4,
                 "cache_read_input_tokens": len(system_text) // 4 if seen else 0,
                 "output_tokens": 1}
        ev({"type":"message_start","message":{"id":"msg_1","model":body["model"],"usage":usage}})
        ev({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}})
        time.sleep(THINK_SECS)
        if body.get('tools'):
            # Web searches: the research agent finds pages; the reviewer spot-checks one.
            researcher = 'research agent' in str(body.get('system', ''))[:200]
            for n, pages in enumerate([PAGES[:2], PAGES[2:]] if researcher else [PAGES[:1]]):
                ev({"type":"content_block_start","index":10+2*n,"content_block":{"type":"server_tool_use","id":f"srv{n}","name":"web_search","input":{}}})
                time.sleep(1.2)
                ev({"type":"content_block_start","index":11+2*n,"content_block":{"type":"web_search_tool_result","tool_use_id":f"srv{n}","content":[{"type":"web_search_result","title":t,"url":u,"encrypted_content":"x","page_age":None} for t, u in pages]}})
        ev({"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}})
        words = reply_for(body).split(' ')
        for i in range(0, len(words), 3):
            ev({"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":' '.join(words[i:i+3]) + (' ' if i+3 < len(words) else '')}})
            time.sleep(0.05)
        ev({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":int(len(words) * 1.3)}})
        ev({"type":"message_stop"})
    def log_message(self, *a): pass

ThreadingHTTPServer(('127.0.0.1', int(sys.argv[1])), H).serve_forever()
