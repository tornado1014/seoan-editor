import { expect, test } from 'vitest';

import { describe } from './describe-error';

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
