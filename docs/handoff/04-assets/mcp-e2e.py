#!/usr/bin/env python3
"""MCP 端對端測試（Linux，需要圖形顯示）。在 web-sandbox-app 先 cargo build，再執行：
   DISPLAY=:1 python3 docs/handoff/04-assets/mcp-e2e.py
使用暫存資料庫與本機測試網頁，不會動到 data/。全部通過時結束碼為 0。"""
import base64, http.server, json, os, pathlib, re, subprocess, sys, tempfile, threading, time

ROOT = pathlib.Path(__file__).resolve().parents[3]
EXE = ROOT / 'web-sandbox-app/target/debug/web-sandbox-app'
PAGE = '''<!doctype html><meta charset=utf-8><title>T</title><body style="margin:0">
<button id=big style="position:fixed;left:0;top:0;width:200px;height:100px" onclick="out.textContent='BIG CLICKED'">big</button>
<div style="height:120px"></div><a href="/two">second</a> <a href="/newtab" target="_blank">newtab</a>
<button onclick="window.open('/popup')">popup</button>
<button onclick="out.textContent='answer '+confirm('delete?')">ask</button>
<form onsubmit="out.textContent='SUBMIT '+q.value;return false"><input id=q aria-label=Name></form>
<p id=out>none</p></body>'''

class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        self.send_response(200)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
        if self.path.startswith('/login'):
            self.send_header('Set-Cookie', 'who=%s; Max-Age=600' % self.path.split('=')[1])
        self.end_headers()
        body = PAGE if self.path == '/' else '<title>P</title><p>PATH %s COOKIE %s</p>' % (self.path, self.headers.get('Cookie'))
        self.wfile.write(body.encode())

    def log_message(self, *args):
        pass

server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
base = 'http://127.0.0.1:%d' % server.server_port
tmp = tempfile.mkdtemp()
env = dict(os.environ, WEB_SANDBOX_DEBUG='1', WEB_SANDBOX_DB_PATH=tmp + '/db', WEB_SANDBOX_WEBVIEWS_DIR=tmp + '/webviews')
proc = subprocess.Popen([str(EXE), '--mcp', '--vision'], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                        stderr=open(tmp + '/stderr', 'w'), text=True)
failures, count = [], 0

def call(tool, **args):
    global count
    count += 1
    request = {'jsonrpc': '2.0', 'id': count, 'method': 'tools/call', 'params': {'name': 'browser_' + tool, 'arguments': args}}
    proc.stdin.write(json.dumps(request) + '\n')
    proc.stdin.flush()
    response = json.loads(proc.stdout.readline())  # stdout 只能有協定內容
    assert response['id'] == count, response
    return response['result']

def text(tool, **args):
    return ' '.join(c.get('text', '') for c in call(tool, **args)['content'])

def check(name, ok, detail=''):
    print('PASS' if ok else 'FAIL', name, '' if ok else str(detail)[:500])
    if not ok:
        failures.append(name)

def ref(snapshot, label):
    return int(re.search(r'\[(\d+)\] [^\n]*"%s"' % label, snapshot).group(1))

def fresh():
    text('navigate', url=base + '/')
    return text('snapshot')

time.sleep(3)
check('沒有目標時回錯誤', call('snapshot')['isError'])
check('列出 profile 與頁面', 'Work' in text('list_profiles') and 'not_opened' in text('list_pages'))
text('select_page', bookmark_id=10, pane=1)
s = fresh()
text('type_text', ref=ref(s, 'Name'), text='abc')
text('press_key', key='Backspace')
r = text('press_key', key='Enter', snapshot=True)
check('按鍵', 'SUBMIT ab' in r, r)

shot = call('screenshot')
check('截圖', not shot['isError'] and shot['content'][0]['type'] == 'image', shot)
png = base64.b64decode(shot['content'][0].get('data', ''))
pathlib.Path('/tmp/mcp-shot.png').write_bytes(png)
w, h = int.from_bytes(png[16:20], 'big'), int.from_bytes(png[20:24], 'big')
check('截圖長邊不超過 1280', 0 < max(w, h) <= 1280, (w, h))
r = text('click_at', x=20, y=20)
s = text('snapshot')
check('座標點擊', 'BIG CLICKED' in s, (r, s))
check('超出範圍的座標', call('click_at', x=99999, y=1)['isError'])
text('navigate', url=base + '/two')
check('換頁後舊截圖失效', call('click_at', x=20, y=20)['isError'])

s = fresh()
r = text('click', ref=ref(s, 'ask'), snapshot=True)
check('對話框不卡住', 'delete?' in r and 'answer false' in r, r)
s = fresh()  # 上一步的 snapshot=True 已讓舊 ref 失效
r = text('click', ref=ref(s, 'newtab'))
time.sleep(1)
s = text('snapshot')
check('target=_blank 在原頁面開', 'PATH /newtab' in s, (r, s))
s = fresh()
r = text('click', ref=ref(s, 'popup'))
time.sleep(1)
s = text('snapshot')
check('window.open 在原頁面開', 'PATH /popup' in s, (r, s))

# 背景頁面截圖會自動放進窗格
text('select_page', bookmark_id=11)
text('navigate', url=base + '/')
check('背景頁面截圖', not call('screenshot')['isError'] and '"state":"pane' in text('list_pages', profile_id=1).split('Calendar')[1][:80])

# 兩個 profile 各自的登入
text('select_page', bookmark_id=10)
text('navigate', url=base + '/login?u=work')
text('select_page', bookmark_id=12)
text('navigate', url=base + '/whoami')
r = text('get_text')
check('別的 profile 拿不到 cookie', 'COOKIE None' in r, r)
text('select_page', bookmark_id=11)
text('navigate', url=base + '/whoami')
r = text('get_text')
check('同 profile 共用登入', 'who=work' in r, r)
check('拒絕非 http', call('navigate', url='file:///etc/passwd')['isError'])

second = subprocess.run([str(EXE)], env=env, capture_output=True, text=True, timeout=20)
check('同一份資料不能開第二個程式', second.returncode == 1 and '另一個' in second.stderr, second)
proc.stdin.close()
check('stdin 關閉後結束', proc.wait(timeout=10) == 0)
check('stdout 沒有多餘內容', proc.stdout.read() == '')
print('%d 項失敗' % len(failures))
sys.exit(1 if failures else 0)
