import { expect, test, vi } from 'vitest';

import { editorLog } from './contracts';
import { describe } from './describe-error';

const invoke = vi.hoisted(() => vi.fn(() => Promise.resolve()));
vi.mock('@tauri-apps/api/core', () => ({ invoke }));

// 워드 불러오기 거절: 까닭마다 고치는 법을 적고, 걸린 문단 자리를 덧붙인다.
test.each([
  ['tracked_changes', '변경 내용을 모두 적용하거나 취소'],
  ['equation', '수식을 그림(PNG · JPG)으로 바꿔'],
  ['symbol_unknown', '같은 글자를 직접 넣은 뒤'],
])('%s', (reason, how) => {
  const error = (place?: string) => ({
    code: 'structure_invalid',
    phase: 'docx_document',
    details: { reason, ...(place ? { place } : {}) },
  });
  expect(describe(error())).toContain(how);
  expect(describe(error('「식은 x」 문단'))).toBe(`${describe(error())} (「식은 x」 문단)`);
});

// 기록 파일은 문제를 알릴 때 붙여 보내는 것이라 원고 글이 남으면 안 된다.
test.each(['「발광층 "A" 의 비밀」 문단', '「앞 글 「비밀」 끝」 다음 문단'])('기록에 원고 글을 남기지 않는다: %s', (place) => {
  const error = {
    code: 'structure_invalid',
    message: `이 워드에는 모르는 기호(「기호」 삽입)가 있어 HLT 로 만들 수 없습니다. (${place})`,
    phase: 'docx_document',
    details: { reason: 'symbol_unknown', place },
  };
  void editorLog(`불러오기 실패 ${JSON.stringify(error)}`);
  const [, { line }] = invoke.mock.calls.at(-1) as unknown as [string, { line: string }];
  expect(line).not.toContain('비밀');
  expect(line).toContain('"reason":"symbol_unknown"');
  expect(line).toContain('"code":"structure_invalid"');
});
