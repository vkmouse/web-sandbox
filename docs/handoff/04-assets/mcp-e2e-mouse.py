#!/usr/bin/env python3
"""驗收條件 3：AI 操作期間，使用者點別的窗格，目標頁面不變。（Linux，需要圖形顯示）
先 cargo build，再執行：
   DISPLAY=:1 python3 docs/handoff/04-assets/mcp-e2e-mouse.py
滑鼠事件經 x11vnc（127.0.0.1:5900，無密碼）送進 :1，效果等同在 noVNC（6080）上用滑鼠點。
只用標準函式庫，使用暫存資料庫與本機測試網頁。全部通過時結束碼為 0。"""
import http.server, json, os, pathlib, re, socket, struct, subprocess, sys, tempfile, threading, time

ROOT = pathlib.Path(__file__).resolve().parents[3]
EXE = ROOT / 'web-sandbox-app/target/debug/web-sandbox-app'
VNC = ('127.0.0.1', 5900)
# 版面常數見 service/layout.rs：左側 bar 啟動時展開 220、窗格頂端網址列 24、間隔 1。
BAR_W, URL_H, GAP = 220, 24, 1

clicked = []

class Handler(http.server.BaseHTTPRequestHandler):
    def do_GET(self):
        if self.path == '/clicked':
            clicked.append(time.time())
            body = 'ok'
        elif self.path == '/b':  # 整個頁面都是可點的，點到就通知伺服器
            body = '<title>B</title><body style="margin:0"><div style="position:fixed;inset:0" onclick="fetch(\'/clicked\')">B</div>'
        else:
            body = '<title>A</title><p>PATH %s</p><input aria-label=Name id=q>' % self.path
        self.send_response(200)
        self.send_header('Content-Type', 'text/html; charset=utf-8')
        self.end_headers()
        self.wfile.write(body.encode())

    def log_message(self, *args):
        pass

class Vnc:
    """最小的 RFB 用戶端，只會送滑鼠事件。"""
    def __init__(self):
        self.s = socket.create_connection(VNC, timeout=5)
        self.s.recv(12)
        self.s.sendall(b'RFB 003.008\n')
        n = self.s.recv(1)[0]
        self.s.recv(n)
        self.s.sendall(bytes([1]))  # 不驗證
        assert struct.unpack('>I', self.s.recv(4))[0] == 0, 'VNC 安全性協商失敗'
        self.s.sendall(bytes([1]))  # shared
        head = self.s.recv(24)
        name_len = struct.unpack('>I', head[20:24])[0]
        self.s.recv(name_len)

    def pointer(self, x, y, mask=0):
        self.s.sendall(struct.pack('>BBHH', 5, mask, x, y))

    def click(self, x, y):
        self.pointer(x, y)
        time.sleep(0.2)
        self.pointer(x, y, 1)
        time.sleep(0.1)
        self.pointer(x, y, 0)
        time.sleep(0.5)

server = http.server.ThreadingHTTPServer(('127.0.0.1', 0), Handler)
threading.Thread(target=server.serve_forever, daemon=True).start()
base = 'http://127.0.0.1:%d' % server.server_port
tmp = tempfile.mkdtemp()
env = dict(os.environ, WEB_SANDBOX_DEBUG='1', WEB_SANDBOX_DB_PATH=tmp + '/db', WEB_SANDBOX_WEBVIEWS_DIR=tmp + '/webviews')
proc = subprocess.Popen([str(EXE), '--mcp'], env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                        stderr=open(tmp + '/stderr', 'w'), text=True)
failures, count = [], 0

def call(tool, **args):
    global count
    count += 1
    proc.stdin.write(json.dumps({'jsonrpc': '2.0', 'id': count, 'method': 'tools/call',
                                 'params': {'name': 'browser_' + tool, 'arguments': args}}) + '\n')
    proc.stdin.flush()
    response = json.loads(proc.stdout.readline())
    assert response['id'] == count, response
    return response['result']

def text(tool, **args):
    return ' '.join(c.get('text', '') for c in call(tool, **args)['content'])

def check(name, ok, detail=''):
    print('PASS' if ok else 'FAIL', name, '' if ok else str(detail)[:500])
    if not ok:
        failures.append(name)

def window_origin():
    """視窗內容區左上角在螢幕上的位置與大小。"""
    # 視窗沒有標題，用 WM_CLASS 找；同一類別還有隱藏的小視窗，取面積最大的那個。
    tree = subprocess.run(['xwininfo', '-root', '-tree'], capture_output=True, text=True).stdout
    found = re.findall(r'(0x[0-9a-f]+) [^\n]*\("web-sandbox-app" [^\n]*?\)\s+(\d+)x(\d+)', tree)
    wid = max(found, key=lambda m: int(m[1]) * int(m[2]))[0]
    out = subprocess.run(['xwininfo', '-id', wid], capture_output=True, text=True).stdout
    get = lambda label: int(re.search(label + r':\s+(-?\d+)', out).group(1))
    return get('Absolute upper-left X'), get('Absolute upper-left Y'), get('Width'), get('Height')

def target_of():
    pages = json.loads(text('list_pages'))
    pages = pages['pages'] if isinstance(pages, dict) else pages
    hit = [p['bookmark_id'] for p in pages if p.get('is_target')]
    return hit[0] if hit else None

time.sleep(3)
ox, oy, w, h = window_origin()
aw, ah = w - BAR_W, h
cw = int((aw - GAP) // 2)
y = oy + int(URL_H + (ah - URL_H) / 2)
pane1 = (ox + BAR_W + cw // 2, y)
pane2 = (ox + BAR_W + cw + GAP + (aw - cw - GAP) // 2, y)

text('set_layout', count=2)
text('select_page', bookmark_id=11, pane=2)
text('navigate', url=base + '/b')
text('select_page', bookmark_id=10, pane=1)
text('navigate', url=base + '/a')
check('目標是 bookmark 10', target_of() == 10, text('list_pages'))

vnc = Vnc()
vnc.click(*pane2)
check('滑鼠真的點到了窗格 2 的頁面', len(clicked) == 1, (clicked, pane2, (ox, oy, w, h)))
check('使用者點別格後目標不變', target_of() == 10, text('list_pages'))
check('目標頁面仍是 A', 'PATH /a' in text('get_text'), text('get_text'))

s = text('snapshot')
ref = int(re.search(r'\[(\d+)\] text input "Name"', s).group(1))
text('type_text', ref=ref, text='hello')
vnc.click(*pane2)
vnc.click(*pane1)
check('再點幾次目標仍不變', target_of() == 10, text('list_pages'))
check('輸入送到目標頁面', 'hello' in text('snapshot'), text('snapshot'))
check('點到的是窗格 2，不是目標', len(clicked) == 2, clicked)

proc.stdin.close()
check('stdin 關閉後結束', proc.wait(timeout=10) == 0)
print('%d 項失敗' % len(failures))
sys.exit(1 if failures else 0)
