// 在頁面裡執行的讀取與操作。每次呼叫都會送進來一次，只有第一次會安裝。
// 結果只透過腳本回傳值交給 Rust，頁面沒有任何可以主動送訊息的通道。
(() => {
  if (window.__wsAuto) return;
  const refs = new Map();
  const ids = new WeakMap();
  let next = 0;
  const SECTIONS = new Set(['NAV', 'MAIN', 'HEADER', 'FOOTER', 'ASIDE', 'SECTION', 'ARTICLE', 'FORM', 'UL', 'OL', 'TABLE', 'DIALOG']);
  const SKIP = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'SVG', 'HEAD']);
  const INTERACTIVE = 'a[href],button,input:not([type=hidden]),select,textarea,summary,[role=button],[role=link],[role=checkbox],[role=radio],[role=tab],[role=menuitem],[role=option],[role=switch],[role=combobox],[contenteditable=""],[contenteditable=true],[onclick]';

  const clean = (s) => (s || '').replace(/\s+/g, ' ').trim();
  const cut = (s, n) => (s.length > n ? s.slice(0, n) + '…' : s);
  const refOf = (el) => {
    let id = ids.get(el);
    if (!id || refs.get(id) !== el) { id = ++next; ids.set(el, id); refs.set(id, el); }
    return id;
  };
  const hidden = (el) => {
    const s = getComputedStyle(el);
    return s.display === 'none' || s.visibility === 'hidden' || el.getAttribute('aria-hidden') === 'true';
  };
  const kids = (el) => (el.shadowRoot ? [...el.shadowRoot.childNodes, ...el.childNodes] : [...el.childNodes]);

  function describe(el) {
    const tag = el.tagName.toLowerCase();
    const type = tag === 'input' ? (el.type || 'text') : '';
    const role = el.getAttribute('role') || (tag === 'a' ? 'link' : tag === 'input' ? type + ' input' : tag);
    const label = clean(
      el.getAttribute('aria-label') ||
      (el.labels && el.labels[0] && el.labels[0].innerText) ||
      (tag === 'input' || tag === 'textarea' || tag === 'select' ? el.placeholder || el.name || '' : el.innerText) ||
      el.title || el.alt || (el.querySelector('img[alt]') || {}).alt || '');
    let extra = '';
    if (type === 'checkbox' || type === 'radio') extra = el.checked ? ' (checked)' : ' (not checked)';
    else if (tag === 'select') extra = ' = ' + JSON.stringify(cut(clean([...el.selectedOptions].map((o) => o.text).join(', ')), 80)) +
      ' options: ' + cut([...el.options].map((o) => clean(o.text)).join(' | '), 200);
    else if ((tag === 'input' || tag === 'textarea') && el.value) {
      extra = ' = ' + JSON.stringify(type === 'password' ? '••••' : cut(el.value, 80));
    }
    if (el.disabled) extra += ' (disabled)';
    return `[${refOf(el)}] ${role} ${JSON.stringify(cut(label, 120))}${extra}`;
  }

  // 把子樹轉成一行一項：文字，或一個可操作的元素。
  function lines(root, depth) {
    const out = [];
    let text = '';
    const flush = () => { const t = clean(text); if (t) out.push(t); text = ''; };
    const walk = (node, level) => {
      if (node.nodeType === 3) { text += node.nodeValue; return; }
      if (node.nodeType !== 1 || SKIP.has(node.tagName.toUpperCase()) || hidden(node)) return;
      if (node.matches(INTERACTIVE)) { flush(); out.push(describe(node)); return; }
      const section = node !== root && SECTIONS.has(node.tagName);
      if (section && depth !== null && level >= depth) {
        flush();
        out.push(`[${refOf(node)}] ${node.tagName.toLowerCase()} (folded) ${JSON.stringify(cut(clean(node.innerText), 60))}`);
        return;
      }
      const block = !getComputedStyle(node).display.startsWith('inline');
      if (block) flush();
      for (const c of kids(node)) walk(c, level + (section ? 1 : 0));
      if (block) flush(); else text += ' ';
    };
    walk(root, 0);
    flush();
    return out;
  }

  const get = (ref) => {
    const el = refs.get(ref);
    if (!el || !el.isConnected) throw new Error(`找不到 ref ${ref}（頁面已經變了）。請重新執行 browser_snapshot。`);
    return el;
  };
  const limit = (text, max) => (text.length > max ? `Truncated: showing ${max} of ${text.length} characters.\n` + text.slice(0, max) : text);
  const bodyText = () => (document.body ? document.body.innerText : '');

  function fire(el, type, init) {
    const Ctor = type.startsWith('key') ? KeyboardEvent : type.startsWith('pointer') ? PointerEvent : MouseEvent;
    return el.dispatchEvent(new Ctor(type, { bubbles: true, cancelable: true, composed: true, ...init }));
  }

  // AI 的動作觸發的對話框不能讓它卡住：動作期間暫時換掉，記下訊息，做完還原。
  // confirm 一律當作按取消、prompt 當作沒輸入。使用者自己操作時的對話框不受影響。
  function quietly(action) {
    const saved = [window.alert, window.confirm, window.prompt];
    const seen = [];
    window.alert = (m) => { seen.push('alert：' + m); };
    window.confirm = (m) => { seen.push('confirm（已按取消）：' + m); return false; };
    window.prompt = (m) => { seen.push('prompt（沒有輸入）：' + m); return null; };
    try {
      const out = action();
      return seen.length ? out + '\n頁面跳出對話框 ' + seen.join('；') : out;
    } finally {
      [window.alert, window.confirm, window.prompt] = saved;
    }
  }

  // 原生輸入（Windows 的 CDP 按鍵與點擊）是「送出之後才在頁面裡發生」，不能像 quietly 那樣包住一段同步動作。
  // 所以改成：裝一次永久的包裝，只有原生輸入的前置腳本（focus、check_click）開的短視窗內才攔截對話框，
  // 視窗外一律交給原本的函式（使用者自己操作時不受影響）；做完由 end_quiet 關窗並取回訊息。
  // 視窗自己會過期（QUIET_MS），工具逾時或失敗時也不會讓使用者之後的對話框被吞掉。
  // 只攔得到視窗內同步跳出的 alert／confirm／prompt；beforeunload 之類的對話框不在其中。
  const QUIET_MS = 3000;
  const quiet = { until: 0, seen: [] };
  const wrapDialog = (name, label, answer) => {
    const original = window[name];
    window[name] = function (m) {
      if (Date.now() >= quiet.until) return original.apply(this, arguments);
      quiet.seen.push(label + m);
      return answer;
    };
  };
  wrapDialog('alert', 'alert：', undefined);
  wrapDialog('confirm', 'confirm（已按取消）：', false);
  wrapDialog('prompt', 'prompt（沒有輸入）：', null);
  const beginQuiet = () => { quiet.until = Date.now() + QUIET_MS; quiet.seen = []; };

  function press(el, el_click) {
    el.scrollIntoView({ block: 'center', inline: 'center' });
    fire(el, 'pointerdown'); fire(el, 'mousedown');
    if (el.focus) el.focus();
    fire(el, 'pointerup'); fire(el, 'mouseup');
    el_click.click();
  }

  const isField = (el) => el && (el.tagName === 'TEXTAREA' || (el.tagName === 'INPUT' && !/^(checkbox|radio|button|submit|file|reset|image)$/.test(el.type)));
  function setValue(el, value) {
    const proto = el.tagName === 'INPUT' ? HTMLInputElement.prototype : HTMLTextAreaElement.prototype;
    Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, value);
    el.dispatchEvent(new Event('input', { bubbles: true }));
  }

  // 沒有 CDP 的平台（Linux）用腳本模擬按鍵，只補常用的預設行為。
  function defaultKey(el, key, text, modifiers) {
    const command = modifiers & 7;
    if (command) { if (modifiers & 2 && key.toLowerCase() === 'a' && isField(el)) el.select(); return; }
    if (key === 'Tab') {
      const all = [...document.querySelectorAll('a[href],button,input,select,textarea,[tabindex]')].filter((e) => !e.disabled && e.tabIndex >= 0 && !hidden(e));
      const next = all[(all.indexOf(el) + (modifiers & 8 ? -1 : 1) + all.length) % all.length];
      if (next) next.focus();
    } else if (key === 'Enter' && el.tagName === 'INPUT' && el.form) el.form.requestSubmit();
    else if ((key === 'Enter' || key === ' ') && el.matches('button,a[href],summary,[role=button]')) el.click();
    else if (isField(el)) {
      const start = el.selectionStart ?? el.value.length, end = el.selectionEnd ?? el.value.length;
      let from = start, insert = text === '\r' ? (el.tagName === 'TEXTAREA' ? '\n' : '') : text;
      if (key === 'Backspace' && start === end) from = Math.max(0, start - 1);
      else if (key !== 'Backspace' && !insert) return;
      setValue(el, el.value.slice(0, from) + insert + el.value.slice(key === 'Delete' && start === end ? end + 1 : end));
      if (el.selectionStart !== null) el.selectionStart = el.selectionEnd = from + insert.length;
    } else {
      const page = window.innerHeight * 0.85;
      const by = { ArrowDown: 40, ArrowUp: -40, PageDown: page, PageUp: -page, ' ': page }[key];
      if (by) window.scrollBy(0, by);
      else if (key === 'Home') window.scrollTo(0, 0);
      else if (key === 'End') window.scrollTo(0, document.documentElement.scrollHeight);
    }
  }

  const measure = () => ({ w: window.innerWidth, h: window.innerHeight, sx: window.scrollX, sy: window.scrollY, dpr: window.devicePixelRatio, url: location.href });

  window.__wsAuto = {
    measure() { return JSON.stringify(measure()); },
    check_click({ expected }) {
      const now = measure();
      if (['w', 'h', 'sx', 'sy', 'url'].some((k) => now[k] !== expected[k])) {
        throw new Error('頁面在截圖之後捲動、縮放或換頁了。請重新執行 browser_screenshot。');
      }
      beginQuiet(); // 緊接著是原生點擊（Windows 的 CDP），對話框在送出之後才會跳出。
      return '';
    },
    click_at({ x, y }) {
      const el = document.elementFromPoint(x, y);
      if (!el) throw new Error('這個位置沒有東西可點。');
      return quietly(() => {
        fire(el, 'pointerdown', { clientX: x, clientY: y }); fire(el, 'mousedown', { clientX: x, clientY: y });
        if (el.focus) el.focus();
        fire(el, 'pointerup', { clientX: x, clientY: y }); fire(el, 'mouseup', { clientX: x, clientY: y });
        fire(el, 'click', { clientX: x, clientY: y });
        return '已點擊。';
      });
    },
    focus({ ref }) {
      if (ref !== null) { const el = get(ref); el.scrollIntoView({ block: 'center' }); el.focus(); }
      beginQuiet(); // 緊接著是原生按鍵（Windows 的 CDP），對話框在送出之後才會跳出。
      return '';
    },
    // 原生輸入做完後由 Rust 呼叫：關掉視窗，回傳視窗內攔到的對話框訊息（沒有就是空字串）。
    end_quiet() {
      quiet.until = 0;
      const out = quiet.seen.length ? '頁面跳出對話框 ' + quiet.seen.join('；') : '';
      quiet.seen = [];
      return out;
    },
    press_key({ key, code, vk, text, modifiers }) {
      const el = document.activeElement || document.body;
      const init = { key, code, keyCode: vk, which: vk, altKey: !!(modifiers & 1), ctrlKey: !!(modifiers & 2), metaKey: !!(modifiers & 4), shiftKey: !!(modifiers & 8) };
      return quietly(() => {
        if (fire(el, 'keydown', init)) defaultKey(el, key, text, modifiers);
        fire(el, 'keyup', init);
        return `已按下 ${key === ' ' ? 'Space' : key}。`;
      });
    },
    snapshot({ max_chars, depth, target }) {
      let root = document.body;
      if (target !== null) root = get(target);
      else if (depth === null) refs.clear();
      if (!root) return 'URL: ' + location.href + '\n(頁面沒有內容)';
      const head = `URL: ${location.href}\nTitle: ${document.title}\n`;
      const body = target !== null && root.matches(INTERACTIVE) ? describe(root) : lines(root, depth).join('\n');
      return limit(head + body, max_chars);
    },
    find({ query, max_results }) {
      const q = query.toLowerCase();
      const all = document.body ? lines(document.body, null) : [];
      const hits = all.filter((l) => l.toLowerCase().includes(q));
      if (!hits.length) return `沒有找到 ${JSON.stringify(query)}。`;
      // 純文字的結果給它所在元素的 ref，方便捲過去或再讀。
      const shown = hits.slice(0, max_results).map((l) => {
        if (/^\[\d+\] /.test(l)) return l;
        const els = [...document.body.querySelectorAll('*')].filter((e) => !SKIP.has(e.tagName.toUpperCase()) && clean(e.textContent).includes(l));
        const el = els[els.length - 1];
        const at = l.toLowerCase().indexOf(q);
        const excerpt = l.slice(Math.max(0, at - 60), at + q.length + 60);
        return el ? `[${refOf(el)}] text ${JSON.stringify(excerpt)}` : JSON.stringify(excerpt);
      });
      return `${hits.length} 筆符合，列出 ${shown.length} 筆：\n` + shown.join('\n');
    },
    get_text({ ref, max_chars }) {
      return limit(ref === null ? bodyText() : get(ref).innerText || get(ref).value || '', max_chars);
    },
    click({ ref }) {
      const el = get(ref);
      if (el.disabled) throw new Error(`ref ${ref} 是停用狀態，不能點。`);
      return quietly(() => {
        press(el, el);
        return `已點擊 ref ${ref}。`;
      });
    },
    type_text({ ref, text, submit }) {
      const el = get(ref);
      el.scrollIntoView({ block: 'center' });
      el.focus();
      // 輸入會觸發頁面的 input／change 處理程式，裡面跳出的對話框也要攔下來，所以整段都包在 quietly 裡。
      return quietly(() => {
        const changed = () => {
          el.dispatchEvent(new Event('input', { bubbles: true }));
          el.dispatchEvent(new Event('change', { bubbles: true }));
        };
        if (el.tagName === 'SELECT') {
          const opt = [...el.options].find((o) => clean(o.text) === text || o.value === text);
          if (!opt) throw new Error(`選單沒有 ${JSON.stringify(text)} 這個選項。`);
          el.value = opt.value;
          changed();
        } else if ((el.tagName === 'INPUT' && !/^(checkbox|radio|button|submit|file|reset|image)$/.test(el.type)) || el.tagName === 'TEXTAREA') {
          // 直接用原型上的 setter，React 之類的框架才會發現值變了。
          const proto = el.tagName === 'INPUT' ? HTMLInputElement.prototype : HTMLTextAreaElement.prototype;
          Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, text);
          changed();
        } else if (el.isContentEditable) {
          el.textContent = text;
          changed();
        } else {
          throw new Error(`ref ${ref} 不是可以輸入的欄位。`);
        }
        if (submit) {
          const key = { key: 'Enter', code: 'Enter', keyCode: 13, which: 13 };
          const go = fire(el, 'keydown', key);
          fire(el, 'keyup', key);
          if (go && el.form && el.tagName !== 'TEXTAREA') el.form.requestSubmit();
        }
        return `已輸入到 ref ${ref}${submit ? ' 並送出' : ''}。`;
      });
    },
    scroll({ ref, direction }) {
      if (ref !== null) { get(ref).scrollIntoView({ block: 'center' }); return `已捲到 ref ${ref}。`; }
      const page = window.innerHeight * 0.85 || 600;
      const root = document.scrollingElement || document.documentElement;
      if (direction === 'top') root.scrollTo(0, 0);
      else if (direction === 'bottom') root.scrollTo(0, root.scrollHeight);
      else root.scrollBy(0, direction === 'up' ? -page : page);
      return `已捲動（${direction}），位置 ${Math.round(root.scrollTop)} / ${root.scrollHeight}。`;
    },
    has({ text, gone }) {
      return bodyText().includes(text) !== gone ? '1' : '0';
    },
  };
})();
