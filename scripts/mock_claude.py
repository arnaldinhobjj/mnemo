"""A stand-in for the Anthropic Messages API, for checking the chat without a real key.

Run:  python3 scripts/mock_claude.py 8765 /tmp/requests.log
Then start the app with ANTHROPIC_BASE_URL=http://127.0.0.1:8765 and connect with the key
sk-ant-test-key-1234 (any other key gets a 401, to check the error path). Every request is
appended to the log file as JSON (path, headers, body) so you can check what the app sent.
The reply streams slowly (SSE, like the real API) and includes an animation block and a
memory palace.
"""
import json, sys, time
from http.server import BaseHTTPRequestHandler, HTTPServer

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

Quick check: why does the camshaft turn at half the crank's speed?"""

class H(BaseHTTPRequestHandler):
    def do_POST(self):
        body = json.loads(self.rfile.read(int(self.headers['content-length'])))
        with open(sys.argv[2], 'a') as log:
            log.write(json.dumps({"path": self.path, "headers": dict(self.headers), "body": body}) + "\n")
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

HTTPServer(('127.0.0.1', int(sys.argv[1])), H).serve_forever()
