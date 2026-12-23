// 업데이트 뒤 첫 실행에 보이는 「새 판에서 바뀐 것」: GitHub Release 본문 → HTML.
import { escapeHtml } from './text';

export type Release = { tag_name: string; body?: string | null; draft?: boolean; prerelease?: boolean };

export const RELEASES_URL = 'https://api.github.com/repos/tornado1014/seoan-editor/releases?per_page=30';

/** `a` 가 `b` 보다 뒤 판인가(점으로 나눈 숫자를 차례로 견준다 · 앞의 v 는 뗀다). */
function isNewer(a: string, b: string): boolean {
  const parts = (v: string) => v.replace(/^v/, '').split('.').map(Number);
  const [x, y] = [parts(a), parts(b)];
  for (let i = 0; i < Math.max(x.length, y.length); i++) {
    const d = (x[i] ?? 0) - (y[i] ?? 0);
    if (d) return d > 0;
  }
  return false;
}

/** 릴리스 노트(`## 제목` · `- 항목` · 문단만 쓴다)를 HTML 로 — 글은 모두 이스케이프한다. */
function notesHtml(body: string): string {
  let html = '';
  let list = false;
  for (const raw of body.split(/\r?\n/)) {
    const line = raw.trim();
    const item = /^[-*]\s+(.*)$/.exec(line);
    if (list && !item) {
      html += '</ul>';
      list = false;
    }
    if (!line) continue;
    if (item) {
      if (!list) html += '<ul>';
      list = true;
      html += `<li>${escapeHtml(item[1])}</li>`;
    } else if (/^#{1,6}\s/.test(line)) html += `<h4>${escapeHtml(line.replace(/^#+\s+/, ''))}</h4>`;
    else html += `<p>${escapeHtml(line)}</p>`;
  }
  return list ? `${html}</ul>` : html;
}

/** `from` 뒤부터 `to` 까지 판의 노트(새 판 먼저 · 초안 · 시험판 제외). 보일 것이 없으면 빈 글. */
export function releaseNotesHtml(releases: Release[], from: string, to: string): string {
  return releases
    .filter((r) => !r.draft && !r.prerelease && isNewer(r.tag_name, from) && !isNewer(r.tag_name, to))
    .sort((a, b) => (isNewer(a.tag_name, b.tag_name) ? -1 : 1))
    .map((r) => `<h3>서안 ${escapeHtml(r.tag_name.replace(/^v/, ''))}</h3>${notesHtml(r.body ?? '')}`)
    .join('');
}
