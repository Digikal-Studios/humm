## humm-gui — Korean (ko) catalog.
##
## Key-for-key port of `../en/humm.ftl` (F-008b). Section comments stay in
## English on purpose: they are developer-facing notes about *where* a key
## renders, identical in every catalog, not translatable copy.
##
## Provenance: wherever a humm string matches a Buzz msgid, Buzz's own
## `ko_KR` translation is used (`buzz/locale/ko_KR/LC_MESSAGES/buzz.po` at
## Buzz `1a6b889`). humm-only strings with no Buzz msgid keep the English
## source value until a dedicated pass fills them.
##
## Product name "humm" is never translated.

##
## Every user-visible string in humm-gui is keyed here and resolved through
## `i18n::tr`/`i18n::tr_args`. Keys are kebab-case, grouped by the view that
## renders them.
##
## This is the source catalog: `en` is `AVAILABLE_LOCALES[0]`, every
## negotiation's final fallback, and the key set every other catalog is
## tested against (`i18n::tests::every_locale_has_exactly_the_en_key_set`,
## both directions). Seventeen sibling catalogs are embedded alongside it --
## `../ca`, `../da`, `../nl`, `../fr`, `../de`, `../es`, `../it`, `../ja`,
## `../lv`, `../pl`, `../pt-BR`, `../ru`, `../tr`, `../uk`, `../zh-CN`,
## `../zh-TW`, `../en` -- all 18 of Buzz `main`'s `ui_locales` codes
## (including `fr`, `tr_TR`, and `ko_KR`). **Adding or renaming a key here
## is not a local edit**: it must land in all eighteen catalogs in the same
## commit, or the completeness tests fail.

## Locale display names (i18n::display_name, F-008a) -- one key per
## i18n::AVAILABLE_LOCALES entry; every catalog carries the *whole* set, so
## the language combo stays fully localized whichever locale is active.
## Source: Buzz's `ui_locales` dict values
## (general_preferences_widget.py:34-50), in Buzz's own dict order.

locale-name-en-us = 영어
locale-name-ca-es = 카탈루냐어
locale-name-da-dk = 덴마크어
locale-name-nl = 네덜란드어
locale-name-fr = 프랑스어
locale-name-de-de = 독일어
locale-name-es-es = 스페인어
locale-name-it-it = 이탈리아어
locale-name-ja-jp = 일본어
locale-name-ko-kr = 한국어
locale-name-lv-lv = 라트비아어
locale-name-pl-pl = 폴란드어
locale-name-pt-br = 포르투갈어(브라질)
locale-name-ru = 러시아어
locale-name-tr-tr = 튀르키예어
locale-name-uk-ua = 우크라이나어
locale-name-zh-cn = 중국어(간체)
locale-name-zh-tw = 중국어(번체)

## Empty-state hero (views/main_window.rs)

hero-drop = Drop media here, or %shortcut
hero-import-button = Import files…

## Task table (views/task_table.rs, F-003) — column headers

table-col-file-name = 파일 이름 / URL
table-col-model = 모델
table-col-task = 작업
table-col-status = 상태
table-col-date-completed = 완료한 날짜
table-col-date-added = 추가한 날짜
table-col-notes = 메모

## Task table — header/row context menus

table-menu-reset-column-order = 열 순서 되돌리기
table-menu-restart = 받아쓰기 다시 시작
table-menu-rename = 이름 바꾸기
table-menu-notes = 메모 추가/편집

## Task table — Task column labels (viewmodel.rs)

task-transcribe = 받아쓰기
task-translate = 영어로 번역

## Task table — status-column phase text (format.rs, F-027, M8) -- a humm
## addition (design spec UX_SPEC.md's ✚ phase list), not a Buzz string, so
## unlike this file's other status texts it goes through `tr` rather than
## staying a literal byte-exact Buzz string.

status-isolating-speech = isolating speech

## Status words and notices added with the UX review fixes.
status-queued = 대기 중
status-canceled = 취소됨
status-skipped = 건너뜀
status-completed = 완료
status-failed = 실패
status-in-progress = 진행 중
status-eta = ETA
status-downloading-model = 모델 다운로드 중
status-downloading-media = Downloading media
status-reducing-noise = reducing noise
table-menu-show-error = Show error
toast-written-to = Written to
toast-postproc-written = Additional files written
toast-postproc-errors = A post-processing step reported an error. The transcription is still complete.
toast-reduction-skipped = Noise reduction did not run; transcription continued.
options-word-timestamps-tooltip = Resize is available later only if word level timings were disabled during transcription. Merge is available later only if word level timings were enabled during transcription.
options-model-will-download = Run downloads this model first. The window stays usable.
prefs-postproc-dfn-runs-before = DeepFilterNet runs before transcription and replaces the audio the model hears.
prefs-postproc-dfn-keep-name = Keep denoised file leaves a file named <name>_DeepFilterNet3.wav next to the source.
prefs-general-export-template-tokens-intro = The spaces inside the braces are part of each token.
prefs-general-export-template-model-type = model_type is always Whisper.cpp.
prefs-general-cookie-label = Cookie file
prefs-general-cookie-browse = Browse…
prefs-general-cookie-caption = HUMM_DOWNLOAD_COOKIEFILE overrides this field when it is set. Leave the field empty to clear it.
prefs-saved = Saved
prefs-save-failed = Could not save preferences:
viewer-saved-neighbor = a neighboring cue was adjusted
viewer-timestamp-unparsed = The previous time was kept. That was not a time.
viewer-timestamp-range = The previous time was kept. The start must be before the end.
speaker-id-save-copies = Save copies this transcript into a new completed row. The original stays as it is.
speaker-id-merge-tooltip = Consecutive lines from the same speaker are joined.
speaker-id-takes-minutes = This can take several minutes. Cancel discards the run.
already-running = humm is already running.
already-running-with-files = humm is already running. The files passed to this launch were not opened. Import them from the window that is already open.
banner-buzz-imported = Imported %n transcriptions from Buzz.
banner-buzz-import-failed = Could not import transcriptions from Buzz. humm will try again the next time it starts.

## Toolbar (views/main_window.rs, F-004; Record unlocked F-004/F-060, Task 10)

toolbar-record = 녹음
toolbar-new-file = 새 파일 받아쓰기
toolbar-new-url = 새 URL 받아쓰기
toolbar-open-transcript = 받아쓴 글 열기
toolbar-open-transcript-tooltip = Select one or more completed transcriptions to open
toolbar-cancel = 받아쓰기 취소
toolbar-clear = 기록 지우기

## Menu bar (views/main_window.rs, F-004)

menu-file = 파일
menu-file-import-file = Import File…
menu-file-import-url = Import URL…
menu-file-import-folder = Import Folder…
menu-help-title = 도움말
menu-help-about = About humm
menu-help-docs = 도움말
menu-help-docs-tooltip = There is no in-app help page.
menu-help-preferences = Preferences…

## Clear-History confirm modal (views/main_window.rs, F-026)
##
## clear-confirm-ok is deliberately "Ok" (lowercase k), not "OK" — Buzz's
## QMessageBox.button(...).setText(_("Ok")) literally relabels its Yes/No
## buttons to that exact casing (main_window.py:249-250). dialog-ok below,
## for the Rename/Notes modals, is a *different* dialog kind (Qt's
## QInputDialog, whose own default OK button is genuinely spelled "OK") —
## the casing difference between the two is intentional Buzz lineage, not
## a typo to "fix" into consistency.

clear-confirm-title = 기록 지우기
clear-confirm-body = 선택한 받아쓰기를 삭제할까요? 이 작업은 되돌릴 수 없습니다.
clear-confirm-ok = 확인
clear-confirm-cancel = 취소
clear-error = Could not delete the selected transcription(s)

## Rename/Notes modals (views/rename_notes.rs, F-026)

rename-title = 받아쓰기 이름 바꾸기
rename-label = 새 이름을 입력하세요:
rename-error = Could not rename
notes-title = 메모
notes-label = 이 받아쓰기에 관한 메모를 입력하세요:
notes-error = Could not save notes
dialog-ok = OK
dialog-cancel = 취소

## Toasts (views/toasts.rs, app.rs, F-026)

toast-completed = Transcription complete
toast-completed-suffix = file(s) written
toast-canceled = Transcription canceled
toast-detail-title = Transcription Failed
toast-detail-open-log = Open log folder
toast-detail-retry = Retry
toast-detail-close = 닫기
retry-error-unavailable = Could not restart: saved options are unavailable

## Store-health banner (views/main_window.rs, app.rs, F-004)

banner-store-health = humm couldn't record history updates — exports still complete; see the log file

## Drag-and-drop overlay (views/main_window.rs, F-021)

drop-overlay-text = Drop to import

## URL-import unavailable tooltip (views/main_window.rs, F-022)
##
## Byte-identical to the queue's own `YTDLP_MISSING` message
## (`humm_core::queue`) — that constant isn't `pub`, so this key duplicates
## it verbatim rather than importing it; keep both in sync if either changes.

url-import-unavailable-tooltip = yt-dlp missing — install it (e.g. `brew install yt-dlp`) or set HUMM_YTDLP

## URL-import dialog (views/url_dialog.rs, F-022)
##
## url-dialog-invalid is byte-exact with Buzz's `import_url_dialog.py`
## `QMessageBox.critical` text — pinned by a unit test. url-dialog-ok/
## url-dialog-cancel are deliberately "Ok"/"Cancel" (not "OK", see
## dialog-ok's own comment above) — Buzz relabels this dialog's
## QDialogButtonBox to exactly that casing (`import_url_dialog.py:25-29`),
## the same convention as clear-confirm-ok/clear-confirm-cancel.

url-dialog-title = URL 가져오기
url-dialog-label = URL:
url-dialog-placeholder = https://example.com/audio.mp3
url-dialog-invalid = 입력한 URL이 올바르지 않습니다.
url-dialog-ok = 확인
url-dialog-cancel = 취소

## Options sheet (views/options_sheet.rs, F-023)

options-model-label = 모델:
options-task-label = 작업:
options-language-label = 언어:
language-detect = 언어 자동 감지
options-word-timestamps = 단어별 시간 정보
options-extract-speech = 음성만 추출
options-extract-speech-missing-tooltip = demucs not found — install it (e.g. `pipx install demucs`) to enable speech extraction
options-export-label = 내보내기:
options-export-txt = TXT
options-export-srt = SRT
options-export-vtt = VTT
options-summary-no-formats = no export selected
options-advanced = Advanced
options-initial-prompt-label = 초기 프롬프트:
options-hf-repo-label = Hugging Face model
options-run = 실행

## Options sheet -- backend selector + Api Key row + LLM translation block
## (F-023 extension, F-041, F-031, Task 14, design spec §7.2). The
## invalid-charset/keyring-save-error modal reuses the
## prefs-general-invalid-key-*/prefs-general-key-save-error-* keys above --
## same underlying keyring entry, same Buzz-exact wording either way.

options-backend-label = Backend:
options-backend-whisper = Whisper
options-backend-openai-api = OpenAI Whisper API
options-api-key-label = API 키:
options-llm-heading = 번역 설정
options-llm-enable = AI 번역 사용
options-llm-model-label = AI 모델:
options-llm-model-presets-button = Presets
options-llm-prompt-label = AI에게 보낼 지시문:

## Folder-watch pill (views/main_window.rs, F-030, design spec §3.3)

folderwatch-pill-watching = Watching { $name }
folderwatch-pill-paused = Paused
folderwatch-pill-pause-tip = Pause folder watching
folderwatch-pill-resume-tip = Resume folder watching

## Update chip + dialog (views/update_notice.rs, F-006, ADR-015)

update-chip-label = 업데이트 있음
update-dialog-title = 업데이트 있음
update-dialog-header = 새 humm 버전이 나왔습니다!
update-dialog-current-version = 현재 버전:
update-dialog-new-version = 새 버전:
update-dialog-release-notes = 릴리스 노트:
update-dialog-open-release-page = Open release page
update-dialog-close = 닫기

## About window (views/about.rs, F-006 gui-manual half)

about-app-name = humm
about-version-prefix = 버전
about-check-button = 업데이트 확인
about-show-logs-button = 로그 보기
about-close-button = 닫기
about-up-to-date = 최신 버전입니다!
about-check-failed = Update check failed — see the log file

## Preferences window shell (views/preferences.rs, F-044/ADR-009)

prefs-title = 환경설정
prefs-tab-general = 일반
prefs-tab-models = 모델
prefs-tab-shortcuts = 단축키
prefs-tab-folder-watch = 폴더 감시
prefs-tab-postproc = Post-processing
prefs-tab-privacy = Privacy

## Preferences General tab, complete (views/prefs_general.rs, F-100,
## design spec §8.1) -- Buzz row order: UI language, font size, the OpenAI
## block, default export file name, Disable GPU.

prefs-general-ui-language-label = 화면 언어
prefs-general-font-size-label = 글자 크기
prefs-general-font-size-custom-label = Custom font size
prefs-general-openai-key-label = OpenAI API 키
prefs-general-openai-key-placeholder = sk-...
prefs-general-key-show = Show
prefs-general-key-hide = Hide
prefs-general-test-button = 테스트
prefs-general-test-title = OpenAI API 키 테스트
prefs-general-test-success-body = API 키가 올바릅니다. humm는 이 키로 Whisper API 받아쓰기와 AI 번역을 합니다.
prefs-general-invalid-key-title = 잘못된 API 키
prefs-general-invalid-key-body = API 키에는 base64 문자(A-Za-z0-9+/=_-)만 쓸 수 있습니다. 다른 문자가 있으면 오류가 날 수 있습니다.
prefs-general-key-save-error-title = 오류
prefs-general-key-save-error-body = OpenAI API 키를 키 저장소에 저장하지 못했습니다
prefs-general-base-url-label = OpenAI 기본 URL
prefs-general-base-url-placeholder = https://api.openai.com/v1
prefs-general-model-label = OpenAI API 모델
prefs-general-model-placeholder = whisper-1
prefs-general-export-template-label = 내보내기 기본 파일 이름
prefs-general-force-cpu-row-label = GPU 끄기
prefs-general-force-cpu-label = CPU만 사용하고 GPU 가속 끄기
prefs-general-force-cpu-tooltip = 큰 모델이 GPU 메모리에 들어가지 않아 humm가 멈추면 켜세요

## Privacy tab (views/preferences.rs, ADR-009, UX §J-11)

privacy-telemetry-checkbox = Send anonymous launch telemetry
privacy-telemetry-disabled-caption = This build has telemetry disabled at compile time.
privacy-telemetry-items-intro = Each launch event includes:
privacy-telemetry-item-app-version = App version
privacy-telemetry-item-system-name = System name
privacy-telemetry-item-os-version = OS version
privacy-telemetry-item-kernel-release = Kernel release
privacy-telemetry-item-cpu-architecture = CPU architecture
privacy-telemetry-item-system-locale = System locale
privacy-telemetry-item-identifier = A random anonymous identifier
privacy-update-checkbox = Check for updates automatically

## Models tab (models_ui.rs, F-044 basic)

models-section-downloaded = 다운로드됨
models-section-available = 다운로드할 수 있음
models-download-button = 다운로드
models-delete-button = 삭제
models-show-location-button = 파일 위치 보기
models-cancel-button = 취소
models-custom-url-label = Custom ggml model URL:
models-delete-confirm-title = 모델 삭제
models-delete-confirm-body = 선택한 모델을 삭제할까요?
models-download-error-title = 오류
models-download-failed = 다운로드 실패
models-speed-badge = { $ratio }× realtime
models-speed-badge-tip = Measured realtime speed from this machine's live recording sessions

## Preferences Shortcuts tab (views/prefs_shortcuts.rs, F-005 editor + ✚
## conflict detection, design spec §8.3). The 20 shortcut-desc-* strings are
## Buzz's own `shortcut.py` descriptions, byte-for-byte.

shortcut-desc-open-record-window = 녹음 창 열기
shortcut-desc-import-file = 파일 가져오기
shortcut-desc-import-url = URL 가져오기
shortcut-desc-open-preferences-window = 환경설정 창 열기
shortcut-desc-view-transcript-text = 받아쓴 글 보기
shortcut-desc-view-transcript-translation = 번역문 보기
shortcut-desc-view-transcript-timestamps = 시간 표시 보기
shortcut-desc-search-transcript = 받아쓴 글에서 찾기
shortcut-desc-search-next = 다음 검색 결과로 이동
shortcut-desc-search-previous = 이전 검색 결과로 이동
shortcut-desc-scroll-to-current-text = 지금 말하는 글로 이동
shortcut-desc-play-pause-audio = 오디오 재생/일시 정지
shortcut-desc-replay-current-segment = 지금 구간 다시 재생
shortcut-desc-toggle-playback-controls = 재생 조작 보이기/숨기기
shortcut-desc-decrease-segment-start = 구간 시작 시간 당기기
shortcut-desc-increase-segment-start = 구간 시작 시간 늦추기
shortcut-desc-decrease-segment-end = 구간 끝 시간 당기기
shortcut-desc-increase-segment-end = 구간 끝 시간 늦추기
shortcut-desc-clear-history = 기록 지우기
shortcut-desc-stop-transcription = 받아쓰기 취소
prefs-shortcuts-press = Press shortcut…
prefs-shortcuts-clear-tooltip = Reset to default
prefs-shortcuts-conflict = Conflicts with { $other }
prefs-shortcuts-reset = 기본값으로 되돌리기

## Preferences Folder Watch tab (views/prefs_folder_watch.rs, F-030c, design
## spec §8.4). Row labels/Browse are Buzz's own `folder_watch_preferences_
## widget.py` strings, ported verbatim. `prefs-fw-disposition-note` is a ✚
## humm-only addition (design spec §3.4) -- Buzz never told users a watched
## file's source is always removed from the input tree (deleted or moved);
## the embedded options form below this section reuses the options-sheet's
## own `options-*`/shared strings above, no new keys needed for it.

prefs-fw-enable = 폴더 감시 사용
prefs-fw-input-folder-label = 입력 폴더
prefs-fw-input-folder-placeholder = /path/to/input/folder
prefs-fw-output-folder-label = 출력 폴더
prefs-fw-output-folder-placeholder = /path/to/output/folder
prefs-fw-browse = 찾아보기
prefs-fw-delete-checkbox = 처리한 파일 삭제
prefs-fw-disposition-note = Once transcribed, the source file is moved into the output folder — or deleted, if Delete processed files is checked.

## Preferences Post-processing tab (views/prefs_postproc.rs, ADR-010, design
## spec §8.5, Task 16 + M8 Tasks 7/8) -- the config home for the native
## post-processing hooks (F-110's resolution: features, not plugins). Section
## titles and field labels/descriptions are Buzz's own `plugins/*/plugin.py`
## `config_fields` strings, ported byte-faithful (they were user-facing
## copy). `prefs-fw-browse`/`dialog-ok` above are reused for this tab's own
## Browse buttons and key-commit-failure modal.

prefs-postproc-header = Skip, noise reduction, and language detection run before transcription. The resizer, summary, and DOCX export run after. A hook failure is logged and never fails the transcription.
prefs-postproc-skip-title = 이미 받아쓴 파일 건너뛰기
prefs-postproc-skip-enable = Enable Skip Already Transcribed
prefs-postproc-skip-check-files = 결과 파일이 있는지 확인
prefs-postproc-skip-check-files-desc = 오디오 파일 옆에 이름이 같은 .txt, .srt, .vtt 파일이 있으면 건너뜁니다
prefs-postproc-skip-check-db = 받아쓰기 데이터베이스에서 확인
prefs-postproc-skip-check-db-desc = 이 파일을 이미 받아썼고 데이터베이스에 기록이 있으면 건너뜁니다
prefs-postproc-dfn-title = DeepFilterNet Noise Reduction
prefs-postproc-dfn-enable = Enable DeepFilterNet Noise Reduction
prefs-postproc-dfn-keep-file = Keep denoised file after transcription
prefs-postproc-langdetect-title = 향상된 언어 감지
prefs-postproc-langdetect-enable = Enable Enhanced language detection
prefs-postproc-langdetect-download-tiny = 쓸 모델이 없으면 tiny 모델 다운로드
prefs-postproc-langdetect-download-tiny-desc = 다운로드한 whisper.cpp 모델이 없으면 언어를 감지할 tiny 모델을 다운로드합니다.
prefs-postproc-resizer-title = 자막 길이 자동 조정
prefs-postproc-resizer-enable = Enable Automatic Transcript Resizer
prefs-postproc-resizer-merge-by-gap = 간격으로 합치기
prefs-postproc-resizer-merge-gap-seconds = 합칠 간격 (초)
prefs-postproc-resizer-split-by-punctuation = 문장 부호로 나누기
prefs-postproc-resizer-punctuation = 문장 부호
prefs-postproc-resizer-split-by-max-length = 최대 길이로 나누기
prefs-postproc-resizer-max-length = 자막 최대 길이
prefs-postproc-summary-title = AI 요약
prefs-postproc-summary-enable = Enable AI Summary
prefs-postproc-summary-api-url = API 기본 URL
prefs-postproc-summary-api-key-label = API 키
prefs-postproc-summary-model = 모델
prefs-postproc-summary-prompt = 요약 프롬프트
prefs-postproc-summary-save-to-notes = 요약을 메모에 저장
prefs-postproc-summary-save-to-file = 요약을 파일로 저장
prefs-postproc-summary-output-folder = 출력 폴더 (파일용)
prefs-postproc-summary-key-save-error-body = Unable to save AI Summary API key to keyring
prefs-postproc-docx-title = DOCX로 내보내기
prefs-postproc-docx-enable = Enable Export to DOCX
prefs-postproc-docx-output-folder = 출력 폴더
prefs-postproc-docx-include-timestamps = 시간 표시 넣기
prefs-postproc-output-folder-hint = 비워 두면 원본 파일 옆에 저장합니다.

## Transcript viewer window (views/viewer.rs, F-080)

viewer-view = 보기
viewer-mode-text = 텍스트
viewer-mode-translation = 번역
viewer-mode-timestamps = 시간 표시
viewer-export = 내보내기
viewer-translate = 번역
viewer-resize = 자막 길이 조정
viewer-identify-speakers = 화자 구분
viewer-find = 찾기
viewer-find-label = 찾기:
viewer-find-placeholder = 찾을 내용을 입력하세요...
viewer-find-clear = 지우기
viewer-find-prev-tooltip = Previous match ({ $shortcut })
viewer-find-next-tooltip = Next match ({ $shortcut })
viewer-empty = No segments — the input may be silence-only
viewer-open-error = Could not open the transcript
viewer-col-start = 시작
viewer-col-end = 끝
viewer-col-text = 텍스트
viewer-col-translation = 번역
viewer-saved = edited · saved
viewer-unsaved-warning = An edit could not be saved — it is kept in memory but not written to disk
viewer-player-loading = Loading audio…
viewer-player-failed = Playback unavailable
viewer-playback-controls = 재생 조작:
viewer-loop-segment = 구간 반복
viewer-loop-segment-tooltip = 받아쓴 글의 구간을 클릭했을 때 반복 재생할지 정합니다
viewer-follow-audio = 오디오 따라가기
viewer-follow-audio-tooltip = 받아쓴 글에서 지금 재생되는 위치를 따라갈지 정합니다. 켜면 지금 말하는 글로 자동으로 이동합니다.
viewer-speed = Speed:
viewer-scroll-to-current = 지금 위치로 이동
viewer-scroll-to-current-tooltip = 지금 말하는 글로 이동

## Transcript viewer -- Translate (views/viewer.rs, F-085, Task 15, design
## spec §7.3). The key-required title/body are byte-exact ports of Buzz's
## `on_translate_button_clicked` (`transcription_viewer_widget.py:1303-1306`).
## viewer-translate-settings-title has no Buzz equivalent: Buzz opens its
## full Advanced Settings dialog from this gate (whose own title is "Advanced
## Settings", reused verbatim as recording-advanced-title); this modal shows
## only the LLM model/prompt fields (options-llm-model-label/
## options-llm-model-presets-button/options-llm-prompt-label, shared with the
## options sheet's block), so it gets its own, narrower title instead.

viewer-translate-key-required-title = API 키 필요
viewer-translate-key-required-body = 환경설정에서 OpenAI API 키를 입력하세요
viewer-translate-settings-title = AI Translation Settings

## Export menu (views/export_menu.rs, F-084)
##
## viewer-export-text/viewer-export-translation are their own keys, not a
## reuse of viewer-mode-text/viewer-mode-translation above — see
## `export_menu::entry_label`'s doc comment.

viewer-export-text = 텍스트
viewer-export-translation = 번역
viewer-export-dialog-title = 파일 저장
viewer-export-filter = 텍스트 파일
viewer-export-failed = The export could not be written — see the log for details
export-written = Written to { $path }

## Transcript resizer window (views/resizer.rs, F-086)
##
## Section labels/tooltips are byte-exact ports of Buzz's
## `transcription_resizer_widget.py` strings.

resizer-settings = 설정
resizer-create-new = 새 받아쓰기로 만들기
resizer-extend-heading = 끝나는 시간 늘리기
resizer-extend-label = 끝나는 시간을 최대 몇 초 늘릴지
resizer-extend-button = 끝나는 시간 늘리기
resizer-resize-heading = 자막 길이 조정 옵션
resizer-resize-label = 원하는 자막 길이
resizer-resize-button = 자막 길이 조정
resizer-resize-disabled-tooltip = 단어별 시간 정보 없이 받아쓴 경우에만 쓸 수 있습니다
resizer-merge-heading = 합치기 옵션
resizer-merge-by-gap = 간격으로 합치기
resizer-split-by-punctuation = 문장 부호로 나누기
resizer-split-by-max-length = 최대 길이로 나누기
resizer-merge-button = 합치기
resizer-merge-disabled-tooltip = 단어별 시간 정보를 켜고 받아쓴 경우에만 쓸 수 있습니다
resizer-merging = Merging…
resizer-merge-error = The merge could not run:
resizer-save-error = The changes could not be saved:

## Speaker-ID window (views/speaker_id.rs, speaker_id.rs, F-087, J-7)
##
## Step-heading/button/checkbox strings are byte-exact ports of Buzz's
## `speaker_identification_widget.py` (`:490,502,506,515,517,543,558,573,578,
## 620`). The three progress-stage labels below the button strings are humm's
## own (Buzz's numbered "N/8 ..." steps are not ported -- design spec §6/this
## milestone's task brief); speaker-id-save-error has no Buzz equivalent
## either (Buzz's own save path cannot fail audibly at all -- UX_SPEC's
## "never silent" terminal-state rule is why humm surfaces one).

speaker-id-step1-heading = 1단계: 화자 구분
speaker-id-step2-heading = 2단계: 화자 이름 정하기
speaker-id-ready-label = 화자를 구분할 준비가 됐습니다
speaker-id-missing-audio-label = 오디오 파일을 찾을 수 없습니다
speaker-id-identify-button = 구분하기
speaker-id-cancel-button = 취소
speaker-id-cancelling = 취소하는 중...
speaker-id-decoding = Decoding audio…
speaker-id-downloading-models = Downloading models…
speaker-id-identifying = Identifying speakers…
speaker-id-play-sample = 음성 들어 보기
speaker-id-merge-checkbox = 같은 화자의 문장 합치기
speaker-id-save-button = 저장
speaker-id-save-error = The changes could not be saved:

## Live-recording window (views/recording.rs, views/audio_meter.rs, F-060)
##
## Buzz-parity strings are byte-exact ports of
## `recording_transcriber_widget.py`/`record_button.py`/`audio_meter_widget.py`.

recording-window-title = 실시간 녹음
recording-model-load-note = First time use of a model may take up to several minutes to load.
recording-advanced-button = 고급...
recording-microphone-label = 마이크:
recording-record-button = 녹음
recording-stop-button = 중지
recording-realtime-warning = { $size } transcribed at { $ratio }× realtime last run — live transcription may fall behind
recording-chunk-skipped-warning = A chunk failed and was skipped: { $detail }
recording-panel-placeholder = 녹음을 누르면 시작합니다...
# Byte-exact Buzz string (`recording_transcriber_widget.py:193`,
# `translation_text_box.setPlaceholderText(_("Waiting for AI translation..."))`).
recording-panel-translation-placeholder = AI 번역을 기다리는 중...
recording-model-downloading = Downloading model… { $percent }%
recording-model-downloading-indeterminate = Downloading model…
recording-model-loading = Loading model…
recording-error-prefix = 새 녹음을 시작하는 중 오류가 발생했습니다:
recording-error-suffix = 오디오 장치를 확인하거나 앱 로그에서 자세한 내용을 확인하세요.
recording-thread-crashed = The recording session ended unexpectedly. Please check the application logs for more information.
meter-average-volume = 평균 음량
meter-queue = 대기열

## Recording advanced-settings sheet (views/recording_advanced.rs, F-060, Task 12)
##
## Byte-exact ports of `advanced_settings_dialog.py`'s labels (`_setup_*_section`,
## `:59-255`) — the LLM-translation block is live as of M6 (F-063, spec §7.4);
## the AI model/prompt fields reuse the shared options-llm-* strings.

recording-advanced-title = 고급 설정
recording-advanced-speech-heading = 음성 인식 설정
recording-advanced-initial-prompt-label = 초기 프롬프트:
recording-advanced-translation-heading = 번역 설정
recording-advanced-llm-enable = AI 번역 사용
# The AI model/instructions fields reuse the shared options-llm-* strings
# (`views::options_sheet::render_llm_model_prompt_fields`), so the recording
# window has no separate model/instructions label keys of its own.
recording-advanced-recording-heading = 녹음 설정
recording-advanced-silence-threshold-label = 무음 기준값:
recording-advanced-mode-label = Live recording mode:
recording-advanced-mode-append-below = 아래에 이어 쓰기
recording-advanced-mode-append-above = 위에 이어 쓰기
recording-advanced-mode-append-and-correct = 이어 쓰며 고치기
recording-advanced-separator-label = 줄 구분 기호:
recording-advanced-step-label = 받아쓰기 간격:
recording-advanced-hide-unconfirmed = 확정되지 않은 글 숨기기
recording-advanced-export-enable = 실시간 녹음 내보내기 사용
recording-advanced-export-folder-label = 내보내기 폴더:
recording-advanced-export-browse = 찾아보기
recording-advanced-export-file-name-label = 내보내기 파일 이름:
recording-advanced-export-file-type-label = 내보내기 파일 형식:
recording-advanced-export-file-type-txt = 텍스트 파일 (.txt)
recording-advanced-export-file-type-csv = CSV (.csv)
recording-advanced-export-max-entries-label =
    Limit export entries
    (0 = export all):
recording-advanced-upload-url-label = Upload URL:
recording-advanced-ok = 확인

## Presentation window + bar (views/presentation.rs, F-065, Task 12)
##
## Byte-exact ports of `recording_transcriber_widget.py:267-482` (the bar)
## and `presentation_window.py` (the window title). `presentation-show-button`
## is humm's own short button label — Buzz's own button is icon-only, its
## tooltip is the byte-exact-cited string (`presentation-show-tooltip`).

presentation-show-button = Show
presentation-show-tooltip = 새 창에서 보기
presentation-text-size-label = 글자 크기:
presentation-theme-label = 테마
presentation-theme-light = 밝게
presentation-theme-dark = 어둡게
presentation-theme-custom = 사용자 지정
presentation-text-color-label = 글자 색
presentation-background-color-label = 배경색
presentation-fullscreen-button = 전체 화면
presentation-window-title = 실시간 자막 화면

## Copy bar (views/recording.rs, F-065 §2.7, Task 12)

recording-copy-button = 복사
recording-copy-tooltip = 받아쓴 글을 클립보드에 복사
recording-copy-copied = 복사했습니다!
recording-copy-nothing = 복사할 내용이 없습니다!

## Buzz feature-gap strings
options-identify-speakers = 화자 구분
options-merge-speaker-sentences = 같은 화자의 문장 합치기
prefs-general-close-to-tray = 닫으면 시스템 트레이로 보내기
prefs-general-minimize-to-tray = 최소화하면 시스템 트레이로 보내기
prefs-general-prevent-sleep = 대기 중인 받아쓰기가 있으면 절전 모드로 들어가지 않기
speaker-id-save-as-new = 새 녹음으로 저장
tray-quit = 종료
viewer-col-speaker = 화자
viewer-assign-speaker = Assign Speaker
viewer-new-speaker = New Speaker…
viewer-new-speaker-title = New Speaker
viewer-new-speaker-prompt = Speaker name:
viewer-export-speakers-docx = DOCX – 화자 포함
viewer-export-speakers-timestamps = 화자가 바뀔 때마다 시간을 넣을까요?
viewer-mode-speakers = 화자
viewer-speaker-all = 모든 화자
viewer-speaker-filter-label = 화자:
viewer-speaker-none = 이 화자가 말한 구간이 없습니다.
viewer-speaker-unassigned = 지정 안 됨
dialog-yes = 예
dialog-no = 아니요
options-identify-speakers-tooltip = 받아쓰기가 끝난 뒤 화자를 구분해 내보낸 글에 화자 이름을 넣습니다. 받아쓰기 시간이 더 걸립니다.
options-gigaam-max-segment = Maximum segment length (seconds)
options-gigaam-max-segment-tooltip = Audio longer than this is split into overlapping segments.
prefs-general-close-to-tray-tooltip = 창을 닫아도 humm를 계속 실행합니다. 완전히 끝내려면 트레이 메뉴에서 종료를 누르세요.
tray-show = humm 열기
tray-title = humm

options-backend-gigaam = GigaAM
prefs-postproc-reexport-title = Re-export after editing
prefs-postproc-reexport-enable = Enable Re-export after editing
prefs-postproc-reexport-file-name = File name
prefs-postproc-gigaam-title = GigaAM speech recognition
prefs-postproc-gigaam-enable = Enable GigaAM speech recognition
prefs-postproc-gigaam-threads = CPU threads
