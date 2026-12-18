'use strict';

/**
 * Parses Cookie Clicker HTML strings (tooltips, upgrade/achievement descriptions,
 * quotes, prices, tags, warning lines, news ticker items, minigame tooltips)
 * into clean TrueColor styled TUI lines with word wrapping.
 */

const { THEME, ATTR_BOLD, ATTR_DIM, ATTR_ITALIC, ATTR_UNDERLINE, stringDisplayWidth } = require('./screen');

function decodeEntities(str) {
  if (!str) return '';
  return String(str)
    .replace(/&bull;/g, '•')
    .replace(/&middot;/g, '·')
    .replace(/&trade;/g, '™')
    .replace(/&copy;/g, '©')
    .replace(/&nbsp;/g, ' ')
    .replace(/&mdash;/g, '—')
    .replace(/&ndash;/g, '–')
    .replace(/&hellip;/g, '…')
    .replace(/&lsquo;/g, '‘')
    .replace(/&rsquo;/g, '’')
    .replace(/&ldquo;/g, '“')
    .replace(/&rdquo;/g, '”')
    .replace(/&#39;/g, "'")
    .replace(/&#34;/g, '"')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&amp;/g, '&');
}

function stripHtml(html) {
  if (!html) return '';
  return decodeEntities(
    String(html)
      .replace(/<br\s*\/?>/gi, '\n')
      .replace(/<\/(div|p|h[1-6]|li|tr|q)>/gi, '\n')
      .replace(/<div[^>]*class="[^"]*line[^"]*"[^>]*><\/div>/gi, '\n───\n')
      .replace(/<[^>]+>/g, '')
  )
    .replace(/[ \t]+\n/g, '\n')
    .replace(/\n{3,}/g, '\n\n')
    .trim();
}

/**
 * Convert Cookie Clicker HTML into styled paragraph runs:
 * Returns array of lines; each line is either `{ divider: true }` or an array of spans:
 * `[{ text, fg, attr }]`.
 */
function parseRichHtml(html, maxWidth = 54) {
  if (!html) return [];
  const raw = String(html);
  const paragraphs = [[]]; // array of span arrays, or { divider: true }

  const styleStack = [{ fg: THEME.text, attr: 0, isTag: false }];
  const curStyle = () => styleStack[styleStack.length - 1];

  const pushNewLine = () => {
    const last = paragraphs[paragraphs.length - 1];
    if (Array.isArray(last) && last.length === 0) return;
    paragraphs.push([]);
  };

  const pushDivider = () => {
    const last = paragraphs[paragraphs.length - 1];
    if (last && last.divider) return;
    if (Array.isArray(last) && last.length === 0) {
      paragraphs[paragraphs.length - 1] = { divider: true };
    } else {
      paragraphs.push({ divider: true });
    }
    paragraphs.push([]);
  };

  const pushText = (txt) => {
    const decoded = decodeEntities(txt).replace(/\s+/g, ' ');
    if (!decoded || decoded === ' ') {
      const last = paragraphs[paragraphs.length - 1];
      if (!Array.isArray(last) || last.length === 0) return;
    }
    let line = paragraphs[paragraphs.length - 1];
    if (!Array.isArray(line)) {
      line = [];
      paragraphs.push(line);
    }
    const st = curStyle();
    if (line.length > 0 && line[line.length - 1].fg === st.fg && line[line.length - 1].attr === st.attr) {
      line[line.length - 1].text += decoded;
    } else {
      line.push({ text: decoded, fg: st.fg, attr: st.attr });
    }
  };

  let i = 0;
  const len = raw.length;
  while (i < len) {
    const lt = raw.indexOf('<', i);
    if (lt === -1) {
      pushText(raw.slice(i));
      break;
    }
    if (lt > i) {
      pushText(raw.slice(i, lt));
    }

    // Find matching '>' respecting quotes
    let p = lt + 1;
    let inQ = null;
    while (p < len) {
      const ch = raw[p];
      if (inQ) {
        if (ch === inQ) inQ = null;
      } else {
        if (ch === '"' || ch === "'") inQ = ch;
        else if (ch === '>') break;
      }
      p++;
    }
    const tagBody = raw.slice(lt + 1, p).trim();
    i = p + 1;
    if (!tagBody || tagBody.startsWith('!')) continue;

    const isClose = tagBody[0] === '/';
    const nameMatch = tagBody.match(/^\/?([A-Za-z0-9]+)/);
    if (!nameMatch) continue;
    const tag = nameMatch[1].toLowerCase();

    if (tag === 'br') {
      pushNewLine();
      continue;
    }

    if (isClose) {
      const popped = styleStack.length > 1 ? styleStack[styleStack.length - 1] : null;
      if (popped && popped.isTag) {
        pushText('] ');
      }
      if (tag === 'q') {
        pushText('”');
        pushNewLine();
      } else if (tag === 'div' || tag === 'p' || tag === 'h1' || tag === 'h2' || tag === 'h3' || tag === 'h4' || tag === 'li') {
        if (!popped || !popped.isTag) pushNewLine();
      }
      if (styleStack.length > 1) styleStack.pop();
      continue;
    }

    const clsMatch = tagBody.match(/class\s*=\s*["']([^"']*)["']/i);
    const cls = clsMatch ? ' ' + clsMatch[1] + ' ' : '';
    const styleMatch = tagBody.match(/style\s*=\s*["']([^"']*)["']/i);
    const inlineStyle = styleMatch ? styleMatch[1] : '';

    if (cls.includes(' line ')) {
      pushDivider();
      if (!tagBody.endsWith('/')) styleStack.push({ ...curStyle() });
      continue;
    }

    if (cls.includes(' icon ') && !cls.includes(' tinyIcon ')) {
      if (!tagBody.endsWith('/')) styleStack.push({ ...curStyle() });
      continue;
    }

    const next = { fg: curStyle().fg, attr: curStyle().attr, isTag: false };

    if (tag === 'b' || tag === 'strong' || tag === 'h1' || tag === 'h2' || tag === 'h3' || tag === 'h4') {
      next.attr |= ATTR_BOLD;
      if (tag === 'h3' || tag === 'h4') next.fg = THEME.gold;
    }
    if (tag === 'i' || tag === 'em' || tag === 'q') {
      next.attr |= ATTR_ITALIC;
    }
    if (tag === 'small') {
      next.fg = THEME.textMuted;
    }

    if (cls.includes(' name ')) { next.fg = THEME.gold; next.attr |= ATTR_BOLD; }
    if (cls.includes(' green ') || cls.includes(' bankSymbolUp ')) next.fg = THEME.green;
    if (cls.includes(' red ') || cls.includes(' warning ') || cls.includes(' bankSymbolDown ')) next.fg = THEME.red;
    if (cls.includes(' gray ') || cls.includes(' grey ')) next.fg = THEME.textMuted;
    if (cls.includes(' price ')) {
      next.attr |= ATTR_BOLD;
      if (cls.includes(' disabled ')) next.fg = THEME.red;
      else if (cls.includes(' heavenly ')) next.fg = THEME.heavenly;
      else if (cls.includes(' lump ')) next.fg = THEME.lump;
      else next.fg = THEME.green;
    }
    if (cls.includes(' tag ')) {
      next.fg = THEME.cyan;
      next.attr |= ATTR_BOLD;
      next.isTag = true;
    }
    if (tag === 'q') {
      pushNewLine();
      next.fg = THEME.textMuted;
    }
    if (inlineStyle) {
      if (/color\s*:\s*#?(?:0f0|6f6|0c0|5f5)/i.test(inlineStyle)) next.fg = THEME.green;
      else if (/color\s*:\s*#?(?:f00|f66|c00|f55)/i.test(inlineStyle)) next.fg = THEME.red;
      else if (/color\s*:\s*#?(?:ff0|fc0|fd0|fa0)/i.test(inlineStyle)) next.fg = THEME.gold;
      else if (/color\s*:\s*#?(?:777|888|999|aaa)/i.test(inlineStyle)) next.fg = THEME.textMuted;
      if (/opacity\s*:\s*0\.[0-6]/.test(inlineStyle)) next.fg = THEME.textMuted;
    }

    if (tag === 'div' || tag === 'p' || tag === 'h1' || tag === 'h2' || tag === 'h3' || tag === 'h4' || tag === 'li') {
      if (!cls.includes(' tag ') && !cls.includes(' price ')) pushNewLine();
    }

    if (!tagBody.endsWith('/')) {
      styleStack.push(next);
    }

    if (tag === 'q') {
      pushText('“');
    } else if (cls.includes(' tag ')) {
      pushText('[');
    }
  }

  // Wrap each paragraph into lines <= maxWidth
  const wrapped = [];
  for (const para of paragraphs) {
    if (para && para.divider) {
      wrapped.push({ divider: true });
      continue;
    }
    if (!Array.isArray(para) || para.length === 0) continue;
    // Trim leading whitespace on paragraph
    const spans = para
      .map((s) => ({ ...s }))
      .filter((s) => s.text.length > 0);
    if (spans.length === 0) continue;
    spans[0].text = spans[0].text.replace(/^\s+/, '');
    if (spans.every((s) => !s.text.trim())) continue;

    let curLine = [];
    let curW = 0;

    for (const sp of spans) {
      const tokens = sp.text.split(/(\s+)/);
      for (const tok of tokens) {
        if (!tok) continue;
        const tw = stringDisplayWidth(tok);
        if (curW === 0 && /^\s+$/.test(tok)) continue;

        if (curW + tw <= maxWidth) {
          curLine.push({ text: tok, fg: sp.fg, attr: sp.attr });
          curW += tw;
        } else if (tw > maxWidth) {
          // Hard split long token (e.g. URL or long save code)
          let chunk = '';
          let cw = 0;
          for (const ch of tok) {
            const w = stringDisplayWidth(ch);
            if (curW + cw + w > maxWidth) {
              if (chunk) curLine.push({ text: chunk, fg: sp.fg, attr: sp.attr });
              wrapped.push(curLine);
              curLine = [];
              curW = 0;
              chunk = ch;
              cw = w;
            } else {
              chunk += ch;
              cw += w;
            }
          }
          if (chunk) {
            curLine.push({ text: chunk, fg: sp.fg, attr: sp.attr });
            curW += cw;
          }
        } else {
          if (curLine.length) wrapped.push(curLine);
          curLine = [];
          curW = 0;
          if (!/^\s+$/.test(tok)) {
            curLine.push({ text: tok, fg: sp.fg, attr: sp.attr });
            curW = tw;
          }
        }
      }
    }
    if (curLine.length) wrapped.push(curLine);
  }

  // Collapse duplicate consecutive dividers & trim outer dividers
  const cleaned = [];
  for (const ln of wrapped) {
    if (ln.divider) {
      if (cleaned.length === 0 || cleaned[cleaned.length - 1].divider) continue;
    }
    cleaned.push(ln);
  }
  while (cleaned.length > 0 && cleaned[cleaned.length - 1].divider) cleaned.pop();
  return cleaned;
}

/**
 * Draw parsed rich lines onto a ScreenBuffer inside (x, y, w, h).
 */
function drawRichLines(screen, lines, x, y, w, maxH, bg = null, scroll = 0) {
  let drawn = 0;
  for (let i = scroll; i < lines.length && drawn < maxH; i++, drawn++) {
    const ln = lines[i];
    const rowY = y + drawn;
    if (ln.divider) {
      screen.drawHLine(x, rowY, w, THEME.border, bg, '─');
      continue;
    }
    let col = x;
    for (const sp of ln) {
      if (col >= x + w) break;
      const used = screen.drawText(col, rowY, sp.text, sp.fg, bg, sp.attr, x + w - col);
      col += used;
    }
  }
  return drawn;
}

module.exports = {
  decodeEntities,
  stripHtml,
  parseRichHtml,
  drawRichLines,
};
