"""A stand-in for the Anthropic Messages API and the two video APIs (Gemini's Veo and
OpenAI's Sora), for checking the chat and explainer videos without real keys or cost.

Run:  python3 scripts/mock_claude.py 8765 /tmp/requests.log
Then start the app with ANTHROPIC_BASE_URL=http://127.0.0.1:8765 and connect with the key
sk-ant-test-key-1234 (any other key gets a 401, to check the error path). Every request is
appended to the log file as JSON (path, headers, body) so you can check what the app sent.
The reply streams slowly (SSE, like the real API) and includes an animation block, a
memory palace and an explainer video storyboard.

Videos: also set GOOGLE_GEMINI_BASE_URL=http://127.0.0.1:8765 (Veo; key test-gemini-key)
and/or OPENAI_BASE_URL=http://127.0.0.1:8765/v1 (Sora; key sk-test-openai), and
MNEMO_VIDEO_POLL_MS=1000 so the app polls quickly. Each clip is "made" after 3 polls and is
a short ffmpeg test pattern. A prompt containing BLOCKME comes back held by the safety filter.
"""
import json, os, subprocess, sys, tempfile, time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

GEMINI_KEY = 'test-gemini-key'
OPENAI_KEY = 'sk-test-openai'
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

```video
{"subject": "Design and Technology", "title": "How a camshaft opens valves", "scenes": [
 {"visual": "A long rod with egg-shaped bumps spins slowly in a dark blue space; a small round valve character bobs down each time a bump passes under it", "narration": "A camshaft is a spinning rod with bumps called lobes, and each lobe pushes a valve open."},
 {"visual": "Close up: a coiled spring squeezes as the valve opens, then springs back and pulls the valve up against a round seat with a soft glow", "narration": "Once the lobe passes, the valve spring snaps the valve shut and seals the cylinder."},
 {"visual": "A big gear and a gear twice its size turn together on a chain; the small gear turns twice for every turn of the big one", "narration": "The camshaft turns at half the crank's speed, so each valve opens once every two turns."}
]}
```"""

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
        if self.path.startswith('/v1beta/'):
            if self.headers.get('x-goog-api-key') == GEMINI_KEY:
                return True
            self.json(400, {"error": {"code": 400, "message": "API key not valid. Please pass a valid API key.", "status": "INVALID_ARGUMENT"}})
        else:
            if self.headers.get('authorization') == f'Bearer {OPENAI_KEY}':
                return True
            self.json(401, {"error": {"message": "Incorrect API key provided.", "type": "invalid_request_error"}})
        return False

    def do_GET(self):
        self.log()
        if not self.video_key_ok():
            return
        path = self.path.split('?')[0]
        if path.endswith(':download') or path.endswith('/content'):
            data = make_clip()
            self.send_response(200); self.send_header('content-type', 'video/mp4')
            self.send_header('content-length', str(len(data))); self.end_headers()
            self.wfile.write(data)
            return
        job_id = path.rsplit('/', 1)[-1]
        job = JOBS.get(job_id)
        if job is None:
            self.json(404, {"error": {"message": "No such job."}})
            return
        job['polls'] += 1
        done = job['polls'] >= 3
        if path.startswith('/v1beta/'):
            op = {"name": f"models/x/operations/{job_id}", "done": done}
            if done:
                port = self.server.server_address[1]
                r = {"@type": "type.googleapis.com/google.ai.generativelanguage.v1beta.PredictLongRunningResponse"}
                if job['blocked']:
                    r["generateVideoResponse"] = {"raiMediaFilteredCount": 1, "raiMediaFilteredReasons": ["The prompt was flagged by the mock filter."]}
                else:
                    r["generateVideoResponse"] = {"generatedSamples": [{"video": {"uri": f"http://127.0.0.1:{port}/v1beta/files/{job_id}:download?alt=media"}}]}
                op["response"] = r
            self.json(200, op)
        else:
            v = {"id": job_id, "object": "video", "progress": min(100, job['polls'] * 34)}
            if not done:
                v["status"] = "in_progress"
            elif job['blocked']:
                v["status"] = "failed"; v["error"] = {"code": "moderation_blocked", "message": "Flagged by the mock filter."}
            else:
                v["status"] = "completed"
            self.json(200, v)

    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers['content-length'])))
        self.log(body)
        if self.path.startswith('/v1beta/') or self.path.startswith('/v1/videos'):
            if not self.video_key_ok():
                return
            prompt = body['instances'][0]['prompt'] if 'instances' in body else body['prompt']
            job_id = f"job{len(JOBS) + 1}"
            JOBS[job_id] = {"polls": 0, "blocked": 'BLOCKME' in prompt}
            if self.path.startswith('/v1beta/'):
                self.json(200, {"name": f"models/x/operations/{job_id}"})
            else:
                self.json(200, {"id": job_id, "object": "video", "status": "queued", "progress": 0})
            return
        if self.headers.get('x-api-key') != 'sk-ant-test-key-1234':
            self.send_response(401); self.send_header('content-type','application/json'); self.end_headers()
            self.wfile.write(b'{"type":"error","error":{"type":"authentication_error","message":"invalid x-api-key"}}')
            return
        self.send_response(200)
        self.send_header('content-type', 'text/event-stream'); self.end_headers()
        def ev(d):
            self.wfile.write(f"event: {d['type']}\ndata: {json.dumps(d)}\n\n".encode()); self.wfile.flush()
        ev({"type":"message_start","message":{"id":"msg_1","model":body["model"]}})
        ev({"type":"content_block_start","index":0,"content_block":{"type":"thinking","thinking":""}})
        time.sleep(0.8)
        ev({"type":"content_block_start","index":1,"content_block":{"type":"text","text":""}})
        words = REPLY.split(' ')
        for i in range(0, len(words), 3):
            ev({"type":"content_block_delta","index":1,"delta":{"type":"text_delta","text":' '.join(words[i:i+3]) + (' ' if i+3 < len(words) else '')}})
            time.sleep(0.05)
        ev({"type":"message_delta","delta":{"stop_reason":"end_turn"},"usage":{"output_tokens":200}})
        ev({"type":"message_stop"})
    def log_message(self, *a): pass

ThreadingHTTPServer(('127.0.0.1', int(sys.argv[1])), H).serve_forever()
