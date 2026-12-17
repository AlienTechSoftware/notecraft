<p align="center">
  <a href="README.md">English</a> · <a href="README.es.md">Español</a> · <a href="README.zh.md">中文</a> · <a href="README.ru.md">Русский</a> · <a href="README.ja.md">日本語</a> · <a href="README.fr.md">Français</a> · <a href="README.de.md">Deutsch</a> · <a href="README.ar.md">العربية</a> · <a href="README.hi.md">हिन्दी</a> · <b>한국어</b> · <a href="README.nl.md">Nederlands</a> · <a href="README.tr.md">Türkçe</a> · <a href="README.fa.md">فارسی</a> · <a href="README.he.md">עברית</a> · <a href="README.ur.md">اردو</a>
</p>


<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/notecraft-social-dark.png">
    <img alt="NoteCraft. 로컬 파일과 사용자가 정한 방식의 동기화를 위한 깔끔한 OneNote 재구현." src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/notecraft-social-light.png" width="100%">
  </picture>
</p>

<p align="center">
  <sub><a href="https://discord.gg/KZfCj8SDr">NoteCraft Discord</a>에서 커뮤니티에 참여하세요. NoteCraft는 독립적인 제3자 오픈소스 프로젝트입니다. ArtCraft, <a href="https://getartcraft.com/">getartcraft.com</a> 또는 <a href="https://discord.com/invite/artcraft">ArtCraft Discord</a>와 제휴, 승인 또는 후원 관계가 없습니다.</sub>
</p>

<p align="center">
  <b>로컬 파일과 사용자가 정한 방식의 동기화를 위한 깔끔한 OneNote 재구현.</b>
</p>

<p align="center">
  NoteCraft는 OneNote 노트북 경험을 처음부터 다시 만든 오픈소스 프로젝트입니다. 노트북, 섹션, 페이지, 사진, 첨부 파일을 기기의 일반 폴더와 파일로 보관합니다. NoteCraft 서버나 계정 없이, 익숙한 도구로 동기화와 백업 방식을 직접 고를 수 있습니다.
</p>

<p align="center">
  <a href="https://notecraft.cloud/"><img src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/try-notecraft-badge.png" alt="NoteCraft 체험하기!" height="40"></a>
  <br>
</p>

<p align="center">
  <a href="https://github.com/AlienTechSoftware/notecraft/actions/workflows/ci.yml"><img alt="main 브랜치 CI 상태" src="https://github.com/AlienTechSoftware/notecraft/actions/workflows/ci.yml/badge.svg?branch=main"></a>
  <a href="https://github.com/AlienTechSoftware/notecraft/releases/latest"><img alt="최신 릴리스, GitHub에서 읽음" src="https://img.shields.io/github/v/release/AlienTechSoftware/notecraft?style=flat-square&color=3b5bdb&label=latest%20release"></a>
  <a href="docs/coverage.json"><img alt="Windows 줄 커버리지, docs/coverage.json에서" src="https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2FAlienTechSoftware%2Fnotecraft%2Fmain%2Fdocs%2Fcoverage.json&query=%24.badges.windows&label=coverage%20%C2%B7%20windows&color=2f9e44&style=flat-square&cb=2"></a>
  <a href="docs/coverage.json"><img alt="Linux 줄 커버리지, docs/coverage.json에서" src="https://img.shields.io/badge/dynamic/json?url=https%3A%2F%2Fraw.githubusercontent.com%2FAlienTechSoftware%2Fnotecraft%2Fmain%2Fdocs%2Fcoverage.json&query=%24.badges.linux&label=coverage%20%C2%B7%20linux&color=2f9e44&style=flat-square&cb=2"></a>
  <img alt="Rust로 작성됨" src="https://img.shields.io/badge/written%20in-Rust-2b47b5?style=flat-square&logo=rust&logoColor=white">
  <img alt="Windows와 Linux에서 실행" src="https://img.shields.io/badge/runs%20on-Windows%20%26%20Linux-3b5bdb?style=flat-square">
  <img alt="MIT 또는 Apache-2.0 라이선스 중 선택" src="https://img.shields.io/badge/licence-MIT%20OR%20Apache--2.0-3b5bdb?style=flat-square">
  <img alt="명령줄, 제어 채널, MCP 서버로 조작 가능" src="https://img.shields.io/badge/agents-CLI%20%C2%B7%20control%20channel%20%C2%B7%20MCP-3b5bdb?style=flat-square">
</p>

<p align="center">
  <img src="docs/images/hero.png" alt="위쪽에 보라색 제목 막대가 있고 빠른 실행 도구 모음, 페이지 제목, 탭 이름이 보이며 리본의 홈 탭이 열려 있는 NoteCraft. 왼쪽 트리에는 두 노트북이 있습니다. 파란색 '내 노트북'에는 주황색 '업무' 섹션 그룹이, 청록색 '아이디어' 섹션이 있습니다. 선택된 페이지 '아이디어 형식'은 제목으로 시작해 체크박스 목록, 번호 목록, 인용문, 표, 수식이 이어집니다. 형식과 저장 상태는 상태 표시줄에 나타납니다." width="100%">
  <br><sub><b>예시 노트북.</b> 리본, 색깔 있는 노트북과 섹션, 그리고 읽힐 때와 같은 글꼴로 쓰인 페이지.</sub>
</p>

<p align="center">
  <a href="#둘러보기">둘러보기</a> ·
  <a href="#왜-notecraft인가">왜 NoteCraft인가</a> ·
  <a href="#지금-되는-것">지금 되는 것</a> ·
  <a href="#빠른-시작">빠른 시작</a> ·
  <a href="#다운로드">다운로드</a> ·
  <a href="#노트가-저장되는-방식">노트가 저장되는 방식</a> ·
  <a href="docs/how-to">사용 방법</a> ·
  <a href="#에이전트와-스크립트를-위해">에이전트와 스크립트를 위해</a> ·
  <a href="#아키텍처">아키텍처</a> ·
  <a href="#테스트-방법">테스트 방법</a> ·
  <a href="#상태와-부족한-점">상태</a> ·
  <a href="#크레딧과-라이선스">크레딧과 라이선스</a>
</p>

## 둘러보기

선택 사항인 로컬 받아쓰기는 `cargo build -p notecraft --features voice`로 사용할 수 있습니다.
자신의 whisper-cli와 모델을 사용하고, 받아쓴 내용을 검토한 다음 일반 실행 취소 및 자동 저장과 함께 삽입하세요.
[받아쓰기 설정과 한계](docs/how-to/dictate.md)를 참고하세요.
이 기능은 기본적으로 꺼져 있습니다. 하드웨어와 모델, 그리고 Windows와 macOS의 음성 기능 검수는 아직 확인되지 않았습니다.

아래의 모든 그림은 NoteCraft 자체이며, 자체 테스트 하네스가 화면 밖에 그린 것입니다(`cargo xtask screenshots`). 목업이 아닙니다.

<table>
<tr>
<td width="50%" valign="top"><img src="docs/images/ribbon-home.png" alt="리본의 홈 탭으로, 클립보드, 기본 텍스트, 스타일, 태그, 메일, 회의 그룹이 있으며, 스타일 상자에는 제목 1과 제목 2 미리보기가, 태그 상자에는 할 일과 중요가 보입니다" width="100%"><p align="center"><sub><b>홈.</b> Office 스타일의 리본: 그룹, 스타일과 태그 갤러리, 아직 만들지 않은 컨트롤은 그렇다고 알려 줍니다.</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/tags.png" alt="'여행'이라는 페이지에 할 일 상자 두 개(하나는 체크됨)와 태그가 붙은 다섯 줄: 중요를 뜻하는 별, 물음표, 아이디어를 뜻하는 전구, 전화, 지구본" width="100%"><p align="center"><sub><b>태그.</b> 할 일, 중요, 질문, 아이디어 등은 페이지에 일반 텍스트로 적히고, 익숙한 표시로 그려집니다.</sub></p></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/images/equations.png" alt="수식 페이지: 본문 안에 흐르는 인라인 분수와 제곱근, 그리고 색이 입혀진 상자 안에 그려진 두 개의 디스플레이 수식, 이차 방정식 공식과 적분이 든 합" width="100%"><p align="center"><sub><b>수식.</b> TeX의 일부를 기본 기능으로 그립니다: 분수, 제곱근, 합, 적분, 크기가 맞춰지는 괄호.</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/dark-default.png" alt="기본 어두운 테마로 본 같은 창: 어두운 면, 밝은 글자, 보라색 강조" width="100%"><p align="center"><sub><b>14개 테마.</b> 밝은 테마와 어두운 테마, 각각 일곱 가지 강조색. 모든 색은 테스트로 명암 대비를 확인합니다.</sub></p></td>
</tr>
<tr>
<td width="50%" valign="top"><img src="docs/images/file-screen.png" alt="파일 화면: 색깔 표지의 노트북 두 개, 각 노트북이 있는 폴더, '폴더 열기' 버튼, 온라인 노트북은 아직 만들어지지 않았다는 안내" width="100%"><p align="center"><sub><b>파일.</b> 노트북과 디스크에서 위치. 만들지 않은 것은 숨기지 않고 알려 줍니다.</sub></p></td>
<td width="50%" valign="top"><img src="docs/images/html-page.png" alt="읽는 모습 그대로의 HTML 페이지: 제목, 굵고 기울인 글자, 링크, 글머리 기호 목록, 할 일 줄, 표, 인용문, 인라인 수식, 연결된 상자로 그려진 Mermaid 다이어그램. 탐색 창에는 중첩된 하위 페이지가 보입니다." width="100%"><p align="center"><sub><b>두 가지 형식.</b> 페이지는 HTML 또는 CommonMark입니다. 같은 편집기, 같은 모습이며 파일은 자기 형식을 유지합니다.</sub></p></td>
</tr>
<tr>
<td colspan="2" valign="top"><img src="docs/images/page-source.png" alt="페이지 소스 보기: 왼쪽에는 페이지 파일 목록인 index.md와 assets/koala.png, 오른쪽에는 페이지 파일 전체가 텍스트로 나오며, ID, 제목, 순서, 날짜가 담긴 머리말이 Markdown 본문 위에 있습니다" width="100%"><p align="center"><sub><b>페이지 안쪽.</b> 페이지가 소유한 파일과 각각의 내용: 머리말과 본문을 포함한 페이지 파일 전체를 읽고 편집할 수 있습니다.</sub></p></td>
</tr>
<tr>
<td colspan="2" valign="top"><img src="docs/images/diagrams.png" alt="두 개의 Mermaid 다이어그램이 있는 페이지, 그 자리에 그려져 있음: 형식별 페이지 원그래프와 월별 페이지 막대 및 선 그래프, 테마 색상 사용" width="100%"><p align="center"><sub><b>다이어그램과 차트.</b> 페이지 안의 Mermaid 원본이 있는 자리에 그려집니다. 클릭해서 편집하세요: 순서도, 시퀀스, 원형, 막대, 선 그래프 등.</sub></p></td>
</tr>
</table>

## 왜 NoteCraft인가

- **노트는 파일입니다.** 노트북은 폴더이고, 페이지는 옆에 사진을 둔 `index.html` 또는 `index.md`입니다.
  아무 편집기에서나 열고, 검색하고, git에 넣거나, 앱을 지워도 됩니다.
- **안을 들여다볼 수 있습니다.** OneNote 섹션은 하나의 바이너리 파일이라 텍스트 편집기에서는 잡음처럼 보입니다.
  NoteCraft의 페이지 소스 보기는 페이지가 가진 파일을 모두 나열하고 각 파일의 내용을 보여 줍니다. 머리말이 포함된 페이지 텍스트, 그림, 사진을 보면서 노트에 무엇이 들었는지 남의 말을 믿지 않고 확인할 수 있습니다.
  [페이지 안 들여다보기](docs/how-to/look-inside-a-page.md)를 참고하세요.
- **동기화는 사용자의 것입니다.** OneDrive, Google Drive, Dropbox, kDrive, Nextcloud, ownCloud, Syncthing 또는 iCloud가 이미 감시하는 폴더에 노트북을 넣으세요. Windows, macOS, Linux에서는 파일 > 새로 만들기와 파일 > 열기가 OneDrive, Google Drive, Dropbox, kDrive, Nextcloud, ownCloud, iCloud 폴더를 자동으로 찾아 줍니다. 찾지 못한 폴더(예: Syncthing 폴더, 또는 Android에서 동기화 앱이 관리하는 폴더)는 찾아보기로 열 수 있습니다. NoteCraft 서버도 계정도 없습니다.
- **깊이 제한이 없습니다.** 노트 앱은 보통 하위 페이지를 한두 단계로 제한합니다. 파일 형식이 그렇게 정했기 때문입니다.
  여기서 페이지는 폴더이므로 원하는 만큼 깊이 중첩할 수 있습니다.
- **익숙합니다.** Office 스타일의 리본, 파일 화면, 색깔 있는 노트북과 섹션, 태그, 할 일 상자, 그리고 바로 쓸 수 있는 페이지. 새로 배울 것이 없습니다.
- **빠르고 작습니다.** [egui](https://github.com/emilk/egui)를 통해 GPU에서 돌아가는 Rust 바이너리 하나입니다.
  Electron도, 브라우저 엔진도, 데이터베이스도 없습니다.
- **스크립트로 다룰 수 있습니다.** 모든 동작은 ID를 가진 명령이며, 창, 명령줄, 루프백 제어 채널, MCP 서버가 같은 명령을 공유합니다.
  그래서 어시스턴트가 클라우드 계정 없이도 노트를 사용할 수 있습니다.
- **솔직합니다.** 미완성인 것은 모두 [docs/gaps.md](docs/gaps.md)와 [ROADMAP.md](ROADMAP.md)에 적혀 있습니다.
  앱도 만들지 않은 것은 "아직 없음"이라고 표시합니다.

## 지금 되는 것

| 영역 | 얻는 것 |
|---|---|
| **구조** | 노트북, 섹션 그룹, 섹션, 페이지가 모두 폴더입니다. 하위 페이지는 깊이 제한 없이 만들 수 있습니다. 모든 단계에서 펼치고 접을 수 있습니다. 새 노트북은 기대하는 대로 섹션 하나와 페이지 하나로 시작합니다 |
| **작성** | 완성된 모습 그대로 페이지에 바로 씁니다. 제목, 굵게, 기울임, 링크, 인용문, 목록을 지원합니다. Enter는 커서 위치에서 줄을 나누고, Tab은 목록 항목을 들여쓰며, Backspace는 줄을 합칩니다 |
| **두 가지 형식** | HTML(기본값)과 CommonMark + GFM 중에서 페이지별, 섹션별, 노트북별, 또는 전역으로 고를 수 있습니다. 편집해도 파일은 자기 형식을 유지합니다 |
| **컨테이너** | 페이지는 한 줄짜리 단이 아니라 상자들이 놓인 종이 한 장입니다. 위쪽 막대로 상자를 옮기고, 오른쪽 가장자리로 크기를 바꿉니다. 상자 전체를 선택해 잘라내거나 복사하거나 지울 수 있고, 각 상자는 페이지 텍스트 안의 요소입니다 |
| **페이지 소스** | `< >` 버튼은 페이지 폴더를 엽니다. 왼쪽에는 페이지가 가진 모든 파일, 오른쪽에는 고른 파일이 나옵니다. 페이지 파일은 본문 위에 머리말(ID, 제목, 날짜)을 보여 주고, 본문은 편집할 수 있습니다. 그림의 SVG는 텍스트로, 사진은 사진으로 보이며, 페이지가 쓰지 않는 파일은 표시됩니다 |
| **오른쪽에서 왼쪽으로** | 아랍어, 히브리어 등이 그려지며, 페이지, 줄, 구간에 방향을 줄 수 있습니다. 방향은 텍스트 자체에 저장되어 함께 옮겨 갑니다. 두 방향이 섞인 줄은 아직 순서를 바꾸지 않습니다 |
| **태그** | 할 일, 중요, 질문, 기억, 정의, 강조, 연락처, 주소, 전화, 웹사이트, 아이디어, 긴급: 페이지에 일반 텍스트로 저장되고, 익숙한 표시로 그려집니다 |
| **다이어그램과 차트** | Mermaid 다이어그램을 코드 블록(Markdown) 또는 `<pre class="mermaid">`(HTML)에 적으면 페이지의 그 자리에 그려집니다: 순서도, 시퀀스, 클래스, 상태, ER, 간트, 마인드맵, 원형, 막대, 선 그래프. 클릭하면 원본을 편집할 수 있습니다. 그릴 수 없는 다이어그램은 이유를 말하고 텍스트로 남습니다 |
| **수식** | KaTeX 스타일의 TeX 수식을 실제 수학 글꼴로 기본 기능으로 그립니다. 인라인과 디스플레이 모두 지원하며, 분수, 제곱근, 합, 적분, 행렬, 경우 나누기, 악센트를 지원하고 시작용 갤러리가 있습니다 |
| **사진과 파일** | 페이지에 파일을 끌어다 놓으면, 페이지 폴더로 복사할지 원래 위치로 연결할지 묻습니다 |
| **색상** | 노트북, 섹션 그룹, 섹션에 아홉 가지 색을 주며, 폴더에 저장됩니다 |
| **테마** | 14개 테마. 밝은 것과 어두운 것이 각각 일곱 가지 강조색을 가지며, 명암 대비는 테스트로 보장됩니다. 해와 달 전환 버튼이 있습니다 |
| **찾기** | 모든 노트북의 모든 페이지에서 검색하며, 발췌문을 보여 줍니다 |
| **리본** | 홈, 삽입, 보기 탭과 페이지 소스 보기와 함께 나타나는 소스 탭. 노트북 전체를 위한 파일 화면 |
| **안전** | 임시 파일과 이름 바꾸기를 거치는 자동 저장. 폴더 규칙 검사기. 모든 명령을 잘못된 매개변수로 테스트 |
| **에이전트** | 표준 입출력의 MCP 서버: 트리, 검색, 페이지 읽기와 쓰기, 노트북 만들기, 임의의 명령 실행. 창이 열려 있으면 사용자가 보는 것도 볼 수 있습니다 |
| **가져오기** | `notecraft-cli import onenote`는 Windows의 Office 메모 앱이 쓰는 `.one` 섹션 파일 폴더를 노트북, 섹션, 페이지, 하위 페이지로 바꿉니다. 두 페이지 형식 모두 가능하며, 사진, 첨부 파일, 손글씨, 그림을 포함합니다. 암호로 보호된 섹션은 아직 읽지 못합니다 |

정직한 현황은 [docs/feature-parity.md](docs/feature-parity.md)(대부분의 사람들이 옮겨 오는 앱과 기능별 비교)와
[docs/gaps.md](docs/gaps.md)(부족하거나 검증되지 않은 것)에 있습니다.

## 빠른 시작

[Rust](https://rustup.rs)가 필요합니다.

```sh
cargo run --release -p notecraft                      # 앱, ~/Documents/NoteCraft 사용
cargo run --release -p notecraft -- --notebooks ./my-notebooks
```

자신의 노트를 건드리지 않고 예시 노트북으로 먼저 해 보세요:

```sh
cargo run -p notecraft-cli -- --notebooks ./demo sample
cargo run --release -p notecraft -- --notebooks ./demo --expand-all
```

생성된 릴리스 파일에서 환영 데모 노트북을 시험해 보려면, 먼저 한 형식을 git이 무시하는 `./my-notebooks` 폴더에 복사하세요. 복사 작업은 `docs/demo/DemoNotebook`에 절대 쓰지 않습니다:

```sh
cargo xtask demo-copy html
cargo run -p notecraft -- --notebooks ./my-notebooks --expand-all
```

CMGFM 버전은 `cargo xtask demo-copy cmgfm`을 사용하세요. `cargo xtask demo`는 공식 데모를 다시 만든 다음 그 내용으로 HTML 임시 복사본을 교체하므로, 그 복사본에 한 편집은 사라집니다. 다시 만들지 않고 의도적으로 복사본을 교체하려면 `cargo xtask demo-copy html --replace`를 사용하세요. 이 명령도 그 복사본의 편집을 버립니다.

## 노트가 저장되는 방식

```text
Notes/                        노트북 폴더
  my-notebook/                노트북            _node.toml
    work/                     섹션 그룹         _node.toml
      projects/               섹션              _node.toml
        project-x/            페이지            index.html + assets/
          index.html
          assets/diagram.png
          meeting-notes/      하위 페이지       index.md + assets/
    ideas/                    섹션              _node.toml (format = "cmgfm")
      format-ideas/
        index.md
```

페이지는 자신의 메타데이터(제목, ID, 순서, 만든 날짜, 고친 날짜)를 머리말(front matter)이나 `<meta>` 태그에 담고 있어서, 복사하거나 옮기거나 동기화한 뒤에도 페이지로 남습니다. 이름 길이와 충돌 복사본까지 포함한 규칙은 [docs/folder-format.md](docs/folder-format.md)에 있습니다.

## 에이전트와 스크립트를 위해

사용자에게 보이는 모든 동작은 ID를 가진 명령이고, 모든 프런트엔드가 같은 명령을 실행합니다:

```sh
notecraft-cli commands                                  # 모든 명령과 매개변수
notecraft-cli run notebook.create name=Work
notecraft-cli run node.create parent=work kind=page title="First page"
notecraft-cli tree
notecraft-cli search "quarterly"
notecraft-cli check work
```

실행 중인 창은 루프백 포트로 조작할 수 있습니다. 위의 스크린샷과 UI 테스트가 이렇게 만들어집니다:

```sh
notecraft --control 0        # 아무것도 출력하지 않습니다. 포트와 키는 control-key.local-PORT에 있습니다
```

JSON 줄로 통신합니다: `engine.execute`, `ui.open`, `ui.caret`, `ui.click`, `ui.key`, `ui.text`, `ui.theme`, `ui.screenshot`, `ui.inspect`. [docs/control-protocol.md](docs/control-protocol.md)와, 코드와 맞추어 테스트로 유지되는 명령 목록 [docs/commands.md](docs/commands.md)를 참고하세요.

어시스턴트는 **Model Context Protocol**을 통해 표준 입출력으로 같은 명령에 접근합니다:

```sh
notecraft-cli mcp                  # 노트북 폴더만, 실행 중인 창 없음
notecraft-cli mcp --connect 54321  # 실행 중인 창, 사용자가 보는 것을 함께 볼 수 있음
```

트리, 검색, 페이지 읽기와 쓰기, 노트북과 노드 만들기, 노트북 검사, ID로 임의의 명령 실행을 위한 도구. 트리, 명령, 임의의 페이지를 위한 리소스. 삭제는 별도의 도구가 아닙니다. stdio로만 동작합니다. 네트워크도, 계정도 없고, 아무것도 업로드하지 않습니다. [docs/mcp.md](docs/mcp.md)를 참고하세요.

## 아키텍처

계층으로 나뉜 Cargo 워크스페이스입니다. `cargo xtask layers`는 크레이트가 하위 계층에만 의존하고, UI 계층 아래의 어떤 것도 egui를 알지 못하도록 검사합니다.

| 계층 | 크레이트 | 역할 |
|---|---|---|
| L0 | `notecraft-model` | 노드 종류, 페이지 형식, 태그, 이름 규칙, ID, 시간 |
| L1 | `notecraft-formats` | HTML과 CommonMark: 머리말, 블록으로 파싱, 블록을 다시 쓰기 |
| L1 | `notecraft-math` | TeX 수식을 그리기 항목으로 조판(RaTeX, 대체용으로 자체 소형 엔진 포함) |
| L1 | `notecraft-onenote` | `.one` 섹션 파일을 읽음: 개정 저장소와 그 객체 |
| L2 | `notecraft-store` | 폴더로서의 노트북: 트리, 페이지, 첨부 파일, 설정, 검색, 검사기 |
| L4 | `notecraft-engine` | 세션과 명령 레지스트리 |
| L6 | `notecraft-ui-egui` | 창: 트리, 리본, 페이지와 그 위에 쓰는 방식, 테마 |
| apps | `notecraft`, `notecraft-cli` | 데스크톱 창과 명령줄 |
| tools | `xtask` | `cargo xtask ci` 등 |

자세한 내용은 [docs/architecture.md](docs/architecture.md)에 있습니다. 사용 안내서는 [docs/how-to](docs/how-to)에 있습니다: 노트북 시작하기, 페이지 쓰기, 줄에 태그 달기, 사진 추가, 동기화, 페이지 형식 고르기, 나에게 맞추기, 스크립트로 다루기, 가져오기 도구로 노트 옮기기.

## 테스트 방법

```sh
cargo xtask ci     # fmt, clippy -D warnings, 모든 테스트, 계층, 자산, 링크, 텍스트 스타일
```

테스트는 292개입니다. 흥미로운 것들:

- **짝을 이루는 픽셀 테스트.** 모든 아이콘은 앱과 독립된 기준 구현이 같은 실행 안에서 그려 보고, 픽셀 단위로 비교합니다. 실패해야 하는 음성 대조군도 있습니다. 골든 이미지는 커밋하지 않으므로 다른 컴퓨터에서 다시 만들 것이 없습니다.
- **화면 없이 구동되는 실제 창.** UI 테스트는 창을 화면 밖에서 열고, 클릭하고, 입력하고, 제어 채널로 페이지를 다시 읽습니다.
- **명암 대비.** 14개 테마의 모든 글자색과 강조색을 배경과 비교합니다.
- **적대적 입력.** 모든 명령을 빈 값, 아주 큰 값, 경로 탈출(..) 값, 절대 경로 값으로 실행합니다. Markdown, HTML, TeX, `.one` 리더에는 쓰레기 데이터를 넣습니다. 어떤 것도 패닉을 일으키면 안 됩니다.
- **왕복 테스트.** 블록 작성기가 쓴 것을 파서가 두 페이지 형식 모두에서 같은 모습으로 다시 읽으므로, 페이지를 편집해도 내용이 몰래 바뀌지 않습니다.
- **파이프 위의 MCP 서버.** `initialize`부터 노트북을 만들고, 쓰고, 검색하고, 검사하기까지 전체 대화가 클라이언트가 쓸 것과 같은 stdio 루프를 지납니다.

[docs/testing.md](docs/testing.md)가 이 방법을 설명합니다. 같은 계열의 Craft 앱들을 따릅니다.

## 다운로드

[최신 릴리스](https://github.com/AlienTechSoftware/notecraft/releases/latest)에 아래 빌드가 나열되어 있고, [모든 릴리스](https://github.com/AlienTechSoftware/notecraft/releases)에는 이전 버전과 그 노트가 남아 있습니다. 파일 이름의 `<ver>`는 버전 번호이며, `SHA256SUMS.txt`에는 모든 파일의 체크섬이 있습니다.

| 빌드 | 설치 프로그램 | 포터블 |
|---|---|---|
| Windows x64 (64비트 Intel 및 AMD) | `notecraft-<ver>-windows-x64.msi` | `notecraft-<ver>-windows-x64-portable.zip` |
| Linux x64 (glibc, 64비트 Intel 및 AMD) | - | `notecraft-<ver>-linux-x86_64.tar.gz` |
| FreeBSD x86_64 (FreeBSD 15.1 이상, 64비트 Intel 및 AMD) | - | `notecraft-<ver>-freebsd-x86_64.tar.gz` |
| Android (64비트 ARM, Android 8 이상) | `notecraft-<ver>-android-arm64.apk` | - |

![FreeBSD에서 테스트, NoteCraft 0.0.25](docs/images/freebsd-0.0.25.png)
*FreeBSD에서 테스트, NoteCraft 0.0.25*

Windows x64, Linux x64, FreeBSD x86_64 빌드를 사용할 수 있습니다. macOS는 [빠른 시작](#빠른-시작)을 참고해 소스에서 직접 빌드하세요.

**빌드에는 아직 코드 서명이 없습니다.** Windows SmartScreen이 "Windows가 PC를 보호했습니다"라고 표시할 수 있습니다. "추가 정보"를 고른 다음 "실행"을 누르세요. 다운로드한 파일은 `SHA256SUMS.txt`로 확인하고, GitHub에서 빌드된 릴리스는 빌드 증명으로 확인하세요: `gh attestation verify <file> --repo AlienTechSoftware/notecraft`.

MSI는 프로그램을 Program Files에 설치하며 관리자 권한이 필요합니다. 별도의 설정 도우미는 처음 실행할 때 선택 사항인 데모 노트북을 일반 노트북 폴더(기본값은 문서)에 넣습니다. 앱 자체는 노트북 폴더만 엽니다. 포터블 zip에서는 같은 설정 흐름을 위해 `notecraft-setup.exe`를, 설정 없이 시작하려면 `notecraft.exe`를 실행하세요. 사용자의 노트북은 일반 폴더로 남으며, 제거해도 그대로 남습니다.

Linux tar 압축 파일은 풀고 나서 풀린 패키지에서 `usr/bin/notecraft`(앱) 또는 `usr/bin/notecraft-cli`(명령줄)를 실행하세요. 이 압축 파일에는 설정 도우미가 들어 있지 않습니다. Debian 패키지와 AppImage는 앱 항목에서 도우미를 시작합니다.

FreeBSD 15.1 이상에서는 root 셸로 압축 파일을 `/usr/local`에 풀어 주세요. 내려받은 파일 이름을 사용하세요. 예:

```sh
tar -xzf notecraft-0.0.25-freebsd-x86_64.tar.gz --strip-components 1 -C /usr/local
```

FreeBSD 14.5의 로더는 필요한 `setgroups` 심볼 버전이 없어서 이 빌드를 시작할 수 없습니다.

Android APK는 새로 만들어졌고 아직 전화기에서 검증되지 않았습니다. 작동 방식은 [android/README.md](android/README.md)에, 아직 할 수 없는 것은 [docs/gaps.md](docs/gaps.md)에 있습니다. 설치하려면 브라우저나 파일 관리자에서 설치를 허용하세요. 노트북은 앱 전용 저장소에 있으며, 앱을 지우면 Android가 함께 지웁니다. 전화기에서는 창이 노트북 목록이나 페이지를 한 번에 하나씩 보여 줍니다.

모든 릴리스는 알파입니다. 야간 릴리스는 GitHub에서 최신으로 표시됩니다. 버전 번호와 빌드 방법은 [docs/releasing.md](docs/releasing.md)에 설명되어 있습니다.

## 로그

데스크톱 앱은 설정 옆에 `notecraft.log`를 씁니다. Windows에서는 `%APPDATA%\NoteCraft\`입니다. 시작 메뉴에서 실행하면 터미널이 없으므로, 버그 보고에 첨부할 파일이 바로 이것입니다. 시작 정보(버전, 폴더), 창이 열리고 닫히는 기록, 그래픽과 창 라이브러리의 경고와 오류, 백트레이스가 포함된 패닉을 기록합니다. 페이지 텍스트는 일부러 기록하지 않지만, 패닉 메시지에는 코드가 다루던 내용이 인용될 수 있으니 공유하기 전에 확인하세요. 1MB를 넘는 로그는 `notecraft.log.old`로 옮겨집니다. `notecraft --version`과 `notecraft-cli --version`은 버전을 출력하며 파일을 쓰지 않습니다.

## 상태와 부족한 점

NoteCraft는 **알파**이며 버전은 0.0.33입니다. 완성된 제품이 아닙니다. 실행되고 테스트도 되어 있지만 아직 끝나지 않았고, 사용된 적이 거의 없으므로 소중한 노트북은 백업해 두어야 합니다. 폴더 형식은 0.1 전에 바뀔 수 있습니다. 다른 Craft 앱들도 자신을 이렇게 설명합니다. 부족한 점은 다음과 같습니다:

- **Windows와 Linux**에서 빌드되고 실행됩니다. 코드는 OS 기능 의존을 피하지만 macOS는 테스트되지 않았습니다.
- **오른쪽에서 왼쪽으로 쓰는 텍스트는 절반만 되어 있습니다.** 아랍어와 히브리어가 그려지고, 페이지, 줄, 구간에 방향을 줄 수 있습니다. 두 방향이 섞인 줄은 여전히 한 가지 순서로 그려지며, 창은 좌우 반전되지 않습니다. 이것은 추측이 아니라 측정된 결과이며, 단계는 로드맵에 있습니다.
- 커서는 egui가 관리하므로 **블록을 가로지르는 선택은 없습니다**.
- **가져오기**는 지금 명령줄에서만 되며, 태그나 암호로 보호된 섹션을 읽지 않습니다.
- **Mermaid 다이어그램**은 페이지에 그려지고, 클릭하면 원본이 열립니다. 한 버전에 고정된 새 렌더러로 그리며, 아주 큰 다이어그램은 거부됩니다.
- 코알라 그림은 소유자가 라이선스를 받은 Windows Copilot으로 만들었습니다(소유자의 진술). 아래 라이선스 대상이 아닙니다. [ATTRIBUTION.md](ATTRIBUTION.md)를 참고하세요.

**버전.** `main`의 버전은 0.0.33입니다. 야간 릴리스는 새 작업이 있는 날마다 다음 패치 번호를 받으므로, 최신 빌드는 [Releases](https://github.com/AlienTechSoftware/notecraft/releases)에서 확인하세요. 그 밖의 변경은 소유자의 승인이 필요합니다. NoteCraft는 Craft 앱들의 버전 규칙을 따릅니다: `MAJOR.MINOR.PATCH`, 아직 0.x, `v0.1.0` 같은 태그, 미리 보기 릴리스는 `0.2.0-rc.1`처럼 하이픈을 씁니다. 마이너 릴리스는 기능을 더하고, 패치 릴리스는 버그를 고치거나 다시 빌드할 뿐입니다. 이 규칙은 Craft 앱들의 공개 태그와 릴리스 가이드에서 가져온 것이며, 그들이 쓴 규칙은 아닙니다. 야간 릴리스는 최신으로 표시된 일반 GitHub 릴리스입니다. [docs/releasing.md](docs/releasing.md)를 참고하세요.

작업 순서는 [ROADMAP.md](ROADMAP.md)에, 전체 목록은 [docs/gaps.md](docs/gaps.md)에 있습니다.

## 후원자

<a href="https://github.com/sponsors/AlienTechSoftware"><img src="https://raw.githubusercontent.com/AlienTechSoftware/notecraft-assets/79f89d2d05db157e769abed00b8fdba1b92828b3/shared/brand/sponsor-button.svg" alt="후원하기" height="32"></a>

[![GitHub Sponsors](https://img.shields.io/github/sponsors/AlienTechSoftware)](https://github.com/sponsors/AlienTechSoftware)

NoteCraft는 AlienTech Software가 지원합니다.

<a href="https://alientech.software/"><img src="https://alientech.software/assets/alientech-software-badge.png" alt="AlienTech Software" height="40"></a>

## 언급

NoteCraft는 OneNote의 오픈소스 대안으로 [I Did My Own](https://idmo.app/p/notecraft)에 등재되어 있습니다.

[![I did my own OneNote](https://idmo.app/badge/notecraft)](https://idmo.app/p/notecraft)

## 크레딧과 라이선스

기여하고 싶으신가요? [기여자 안내](CONTRIBUTING.md)부터 읽고, 프로젝트 기술은 [`AGENTS.md`](AGENTS.md), 개발 흐름은 [`README_DEV.md`](README_DEV.md)를 참고하세요.

NoteCraft는 클린룸 방식으로 만든 프로젝트입니다. `.one` 리더는 Microsoft가 공개한 명세([MS-ONESTORE] 및 [MS-ONE])와, 그 파일을 쓰는 앱을 사용하는 것에 근거해 만들었습니다. 그 앱의 코드나 자산은 사용하지 않았습니다. 형식 작업에 관한 메모는 [docs/research](docs/research)에 있습니다.

창의 아이콘은 코드로 그려지며 아이콘 파일은 없습니다. 글꼴은 [egui](https://github.com/emilk/egui)에 포함된 것입니다. `assets/`와 `docs/images/`의 모든 파일은 출처를 밝히는 행이 [ATTRIBUTION.md](ATTRIBUTION.md)에 있으며, 행이 빠지면 빌드 검사가 실패합니다.

NoteCraft는 [MIT](LICENSE-MIT) 또는 [Apache-2.0](LICENSE-APACHE) 이중 라이선스로, 원하는 쪽을 고를 수 있습니다. 같은 계열의 Craft 앱들과 같습니다. 저작권은 2026 AlienTech Software 및 NoteCraft 기여자에게 있으며, 필요한 고지는 [NOTICE](NOTICE)에 있습니다. 코알라 그림은 이 라이선스에 포함되지 않습니다. 소유자가 라이선스를 받은 AI 도구로 만들었으며, [ATTRIBUTION.md](ATTRIBUTION.md)를 참고하세요.
