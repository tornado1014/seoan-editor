---
name: seoan
description: >
  서안(Seoan) 명령줄 hlt-cli 로 KIPO 전자출원 문서를 만들고 바꾸고 고친다 — .HLT 명세서 · 의견서 · 보정서 ·
  제출파일(.hlz/.fin). Use when the user wants to read or edit an .HLT, save an .HLT as Word (.docx),
  build an .HLT from Word/KIPO XML, start and fill a blank 명세서 (특허 · 실용신안 · PCT) or a new 의견서, make a 보정서 from a 최종본 .fin,
  run the 제출 전 점검, print an .HLT to PDF, or export/validate KIPO submission XML — from an agent harness or any shell.
---

# seoan — 하네스용 서안 API

모든 명령은 `hlt-cli <명령> …` 이고 stdout 에 **JSON 한 줄**(봉투)을 낸다.
판정은 봉투로만 한다: `ok: true` 면 성공 · 아니면 `error.code`(`output_exists` · `revision_conflict` …).
인자가 틀리면 `error.phase` 가 `usage` 이고 `error.details.usage` 에 그 명령의 사용법이 온다. 명령 이름이 틀리면 `details.did_you_mean` 이 가까운 명령을 알려 준다.
명령 목록 = `hlt-cli help` · 한 명령의 사용법과 요청(`--operations`) JSON 스키마 = `hlt-cli help <명령>` · 판 번호 = `hlt-cli version`.
종료 코드 0 = 성공 · 2 = 실패 · 64 = 인자 잘못.

**규칙**
- 출력은 늘 **없는 새 파일**이다. 있으면 `output_exists` 로 거부한다 — 원본은 절대 덮이지 않는다. 다시 할 땐 새 이름으로.
  예외: `export-fin` · `export-amendment` 는 `--overwrite` 를 주면 있는 `.fin` · `.dta` 를 덮는다(사용자가 덮으라고 했을 때만 · 임시 파일에 다 쓴 뒤 바꿔 끼운다).
- 다루는 것은 **미공개 출원**이다. 파일 · 본문을 외부 서비스에 올리지 마라.
- 고친 `.HLT` 는 `hlt-cli verify <file>` 로 확인한다(`ok: true`).
- 실행한 명령은 한 줄씩 감사 로그에 남는다(인자 · 결과 · 걸린 시간 — 본문 없음). 맥은 `~/Library/Logs/io.github.tornado1014.seoan/cli-audit.jsonl` · `SEOAN_AUDIT_LOG=<경로>` 로 옮기고 `off` 로 끈다.

## 설치

```bash
command -v hlt-cli || cargo install --path <seoan-editor 저장소>/crates/hlt-cli
```

## 레시피

### 1. 읽기
```bash
hlt-cli inspect doc.HLT --kind paragraphs [--limit 500 --cursor <next_cursor>]   # id = "paragraph:N", text
hlt-cli inspect doc.HLT --kind tables|cells|images                               # 표 · 칸(id = "cell:…") · 그림 id
hlt-cli inspect-formats doc.HLT · inspect-cell-formats doc.HLT                    # 글자서식(굵게 · 첨자 …) 구간
hlt-cli inspect-docx in.docx · inspect-kipo-xml in.xml · inspect-hml in.hml
hlt-cli verify doc.HLT
```

### 2. Word 로 저장
```bash
hlt-cli export-docx doc.HLT doc.docx
```
표제(【발명의 설명】 · 【청구항 1】 …)는 나오고 식별번호(【0001】)는 안 나온다. 표(병합 칸) · 그림 · 굵게/첨자 유지 · 줄 간격 배수 2.8.

### 3. Word · KIPO XML → .HLT 명세서
```bash
hlt-cli generate-hlt spec.docx spec.HLT --dialect pct-patent            # PCT 국내진입
hlt-cli generate-hlt spec.docx spec.HLT --dialect patent-specification-ko # 국내출원
```
HLT 는 CP949 로 저장한다. CP949 밖 글자(`−` `é` NBSP …)는 대응표로 바뀌고 결과의 `cp949_substitutions` 에 남는다.
대응표에 없는 글자(CP949 밖 첨자 `⁵` · 이모지)는 `cp949_invalid`(`details.chars` = 전부)로 멈춘다 — 사용자에게 보여 주고
고른 대응을 `--substitutions map.json`(`{"⁵": "^5"}` · 빈 글 = 지움)으로 다시 준다.

### 4. 글 고치기 — `edit-as-new`
앱에서 고치는 것과 같은 길이다. 빈 문단 채우기 · 문단 나누기/붙이기 · 표 칸 글 · 그림 넣기/바꾸기를 **한 요청**으로 건다.
```json
{"operations": [
  {"paragraph_id": "paragraph:3", "text": "새 글\n둘째 문단"},
  {"merge": "paragraph:7"},
  {"cell_id": "cell:0:1:2", "text": "25 mm"},
  {"insert_picture_after": "paragraph:40", "image": "/경로/도1.png"},
  {"image_id": "image:2", "image": "/경로/새도면.jpg"}
]}
```
```bash
hlt-cli edit-as-new doc.HLT doc-2.HLT --operations ops.json
```
- id 는 모두 **입력 파일**의 `inspect` id 다(거는 차례는 명령이 맞춘다). 문단 id 는 차례라, 나눠 부르면 두 번째부터는 새 파일을 다시 `inspect` 해야 한다. 그래서 한 요청에 담는다.
- `text` 의 `\n` = 문단 나누기 · `merge` = 앞 문단에 붙이기. 표가 든 문단은 거절한다(칸은 `cell_id`).
- 그림은 `text` 에서 `_` 한 글자로 보인다. 그림이 든 문단을 고칠 때 `_` 를 그대로 두면 그림이 남고, 빼면 그림이 지워진다(`warnings` 로 알린다).
- 한 요청에서 서로 덮는 고침(같은 문단에 `text` 둘 · `merge` 로 붙일 자리 앞에 넣는 그림)은 `operations_conflict` 로 거절한다. `details.operation` = 요청의 몇째 고침인지. 모르는 이름의 칸이 있으면 `operation_unknown`.
- CP949 밖 글자는 대응표로 바뀌고 결과의 `cp949_substitutions` 에 남는다 — 비어 있지 않으면 사용자에게 보여 준다.
- 표제(【청구항 3】 …)의 글을 고치면 왼쪽 구조 창의 이름도 따라 바뀐다.
- 고친 파일은 서안이 다시 굽는다(내용 · 서식은 그대로 · 쪽 배치는 다시 잰다).
- `text` 안에 새 줄로 쓴 【…】은 제출 XML 에서는 표제로 읽히지만 HLT 의 구조(왼쪽 구조 창)에는 등록되지 않는다. 【청구항 N】을 새로 넣는 일은 앱의 「식별항목 넣기」가 낫다.

**글자 몇 개만 고칠 때(원본 바이트를 최대한 두고):**
1. `inspect --kind paragraphs` 로 고칠 문단 id 를 찾는다.
2. `edits.json` = `[{"paragraph_id": "paragraph:3", "replacement": "새 글"}]`
3. 해시 · 판(revision)은 손으로 쓰지 말고 도우미로 채운다:
   ```bash
   python3 <이 스킬>/ops.py doc.HLT edits.json > ops.json
   hlt-cli edit-plan-variable doc.HLT --operations ops.json     # 미리 보기: decisions[].status = ready
   hlt-cli save-variable-as-new doc.HLT doc-2.HLT --operations ops.json
   ```
   `skipped` 의 `reason: source_mismatch` = 문단 글이 바뀌었다 → ops.py 를 다시 돌려라. `plain_code_unavailable` = 빈 문단 · `hidden_controls_unsupported` = 표가 든 문단 · `image_marker_changed` = 그림 자리 `_` 가 바뀌었다 → `edit-as-new`(칸은 `cell_id`)로 고친다. `section_anchor_unsupported` = 【…】 표제의 길이가 바뀐다(바이트 수가 같을 때만 여기서 되고, 그때도 왼쪽 구조 창의 이름은 그대로 남는다) → `edit-as-new`.

**서식 · 표 · 문단모양** (요청 형식 = `hlt-cli help <명령>` 의 `request_schema`)
- 글자서식: `format-plan` → `save-formats-as-new` · 표 칸 글자서식: `cell-format-plan` → `save-cell-formats-as-new`
- 표 넣기 · 줄 · 칸 · 병합 · 분할: `table-plan` → `save-table-as-new`
- 정렬 · 들여쓰기: `set-paragraph-shapes-as-new` · 식별번호 매기기: `hlt-cli number-paragraphs doc.HLT numbered.HLT`

### 5. 빈 명세서 · 의견서 새로 쓰기
빈 명세서(앱 「새 명세서…」와 같은 서식). 종류 기본값은 `patent`, 선택사항은 쓴 것만 켠다:
```bash
hlt-cli new-spec spec.HLT --kind patent --drawings          # patent | utility | pct · --deferred(청구범위 제출유예) · --industrial(산업상 이용가능성)
hlt-cli inspect spec.HLT --kind paragraphs                  # 표제 바로 아래 빈 문단의 id 를 찾는다
hlt-cli edit-as-new spec.HLT filled.HLT --operations ops.json   # 4번 — 빈 문단을 한 번에 채우고 【도 N】 뒤에 도면을 넣는다
hlt-cli check-submission filled.HLT                         # 7번
```
실용신안은 도면이 늘 있고 PCT 는 제출유예가 없다 — `result` 에 실제로 적용한 선택사항이 나온다.
내용이 이미 Word 로 있으면 3번이 빠르다. 통특기 서식 파일(`.frm`)로 시작하려면 `hlt-cli new-from-template form.frm new.HLT`.

새 의견서:
본문을 글 파일로 쓴다 — **줄 하나 = 문단 하나**, 빈 줄 = 빈 문단. 【의견내용】 표제는 자동으로 붙는다.
```bash
hlt-cli new-opinion opinion.HLT --body body.txt
hlt-cli export-fin opinion.HLT opinion.fin --hlz-name opinion.hlz --app-date 2026-10-19 --app-time 20261019120000
```

### 6. 보정서
```bash
hlt-cli open-package final.fin current.HLT        # 최종본(.fin) · 제출파일(.hlz) → .HLT
# 4번으로 current.HLT → amended.HLT
hlt-cli export-amendment final.fin amended.HLT amended.fin --dta-name amend.dta --date 2026-10-19   # 보정서가 붙은 새 .fin
hlt-cli export-amendment before.HLT amended.HLT amend.dta                                            # 보정서 .dta 만
```
`open-package` 의 `warnings` = 읽지 못한 번호 문단 · 서열목록. HLT 와 거기서 만든 파일에는 그 내용이 없다 — 사용자에게 번호를 알린다(보정서에는 고친 곳만 담기니 새로 써 넣지 않는다).

문단을 나누거나 붙인 보정은 고침과 보정서를 한 번에 낸다(식별번호가 이어진다):
```bash
hlt-cli edit-as-new final.fin amended.HLT --operations ops.json --amendment amended.fin --dta-name amend.dta --date 2026-10-19
```
결과의 `claim_issues`(인용 문제) · `marks`(바뀐 · 새 · 지운 항) · `basis`(보정 근거 문단 후보)를 사용자에게 보여 준다.

OA 검토보고서(Word)의 보정안을 그대로 걸 수 있다:
```bash
hlt-cli review-report report.docx                 # 보정안 · 오기 후보
# ops.json = {"operations": [{"review": "/경로/report.docx", "proposal": 1}]}   (오기 후보를 고르려면 "notes": [0, 2])
```

### 7. 제출 전 점검 · 인쇄 · 제출 XML
```bash
hlt-cli check-submission doc.HLT                  # 앱의 「제출 전 점검」과 같다 · 읽기만 · .hlz · .fin 도 된다
```
`errors` = 접수 전에 고칠 것 · `warnings` = 눈으로 확인할 것. `issues[]` 마다 `severity` · `kind` · `code`(통특기 오류코드 · 있는 것만) · `paragraph_id` · `detail` 이 온다.
점검을 마치면 걸린 것이 있어도 `ok: true` 다 — `errors` 를 보고 판단한다. **제출파일을 만들기 전에 돌리고, 남은 오류는 사용자에게 보여 준다.**
`export-fin` · `export-kipo-xml` 도 오류가 남은 채 만들면 그 오류를 `warnings` 에 적는다 — 비어 있지 않으면 접수하기 전에 사용자에게 알린다.
【실시예 N】 · 【비교예 N】 처럼 제출파일에 제자리가 없는 표제는 그 줄이 빠지고 아래 글만 실린다. 남기려면 【 】 없이 「실시예 1」로 쓴다.
```bash
hlt-cli print-pdf doc.HLT doc.pdf --font <바탕 .ttc/.ttf> [--font-index 1]
hlt-cli render doc.HLT shots --font <바탕 .ttc/.ttf> [--font-index 1] [--page 3] [--grid]   # 쪽마다 PNG(인쇄 PDF 와 같은 그림) — 고친 결과를 눈으로 본다
hlt-cli export-kipo-xml doc.HLT doc.xml
hlt-cli validate-kipo-xml doc.fin --schema-dir <Epasl/INCLUDE/Schema>
hlt-cli check-claims doc.HLT --checker-dir <청구항 점검기 폴더>
```

### 8. 번역 수 대조
```bash
hlt-cli check-numbers doc.HLT source.docx     # 원문 = .docx · .pdf · XLIFF(.xlf · .xliff · .txlf · .mxliff)
```
원문과 짝지은 문장(짝이 문단뿐이면 문단)마다 수를 견준다. `mismatches[]` 의 `only_in_target` = 번역문에만 있는 수 · `only_in_source` = 원문에만 있는 수.
- 대조한 범위는 `pairs` 다. 짝이 없는 문단은 보지 않는다 — `unpaired` 가 그 문단 id 다(`pairs` 가 0 이면 본 것이 없다 · `warnings`).
- 원문이 Word · PDF 면 어긋남은 문단 단위로 온다. 수가 어긋난 문단이 짝 없이 남을 수도 있으니 `unpaired` 는 눈으로 본다. XLIFF 는 문장 단위다.
- 두 자리 이상만 본다(「제1」 대 first). 단위는 견주지 않는다. 글로 쓴 수(「10만」 대 100,000)는 어긋난 것으로 나온다 — 사람이 가른다.

## 한계
- 식별항목 표제(【청구항 N】 · 【도 N】 등)를 새로 넣고 지우기 · 수식/화학식 그리기는 아직 앱에서만 된다.
- `repack-as-new`(내용을 바꾸지 않고 다시 묶기)는 파일이 깨졌는지 가르는 진단용이다.
- Word 내보내기는 줄 · 쪽을 Word 가 다시 흘린다(HLT 쪽과 같지 않다).
