# CorgiStudy (Pure Rust Edition)

**CorgiStudy Pure Rust** là ứng dụng quản lý học tập, tập trung và ôn luyện tất-cả-trong-một dành cho macOS, được viết lại hoàn toàn bằng **100% Pure Rust** (`edition = "2021"`, tương thích từ `rustc 1.81.0+`). Ứng dụng thay thế kiến trúc Electron/WebView nặng nề bằng giao diện đồ họa gốc siêu nhẹ (`eframe` + `glow`), khởi động tức thì, tiêu thụ cực ít RAM/CPU và giữ nguyên **100% tương thích ngược** với thư mục dữ liệu `CorgiStudy/` hiện có.

---

## 1. Chiến lược tối ưu RAM, CPU & Dung lượng Binary

CorgiStudy được thiết kế xoay quanh kỷ luật tiết kiệm tài nguyên nghiêm ngặt:

- **Backend đồ họa `glow` siêu gọn**: Sử dụng `eframe 0.29` với `default-features = false, features = ["glow"]` (OpenGL gốc trên macOS), loại bỏ hoàn toàn các thư viện cồng kềnh như `wgpu`, `resvg`/`usvg`, `font-kit` hay `syntect`.
- **Font Subsetting nhúng trực tiếp (~160 KB tổng cộng)**: Tắt `default_fonts` của `egui` và chỉ nhúng 3 bộ font đã cắt gọn bằng `hb-subset` trong `assets/fonts/`:
  - `Inter-Vietnamese.ttf` (~53 KB) — đầy đủ toàn bộ dấu tiếng Việt tổ hợp (`U+1EA0–U+1EF9`, `Đ/đ`, `Ă/ă`, `Ơ/ơ`, `Ư/ư`).
  - `JetBrainsMono-Vietnamese.ttf` (~84 KB) — hiển thị code & công thức sắc nét.
  - `corgi-icons.ttf` (~22 KB) — bộ icon vector tối giản, sắc nét ở mọi độ phân giải Retina.
- **Streaming Audio & Procedural Ambient (`corgi-audio`)**:
  - Giải mã luồng âm thanh trực tiếp qua `rodio` + `symphonia` (MP3/WAV/OGG/FLAC) thay vì giải nén toàn bộ PCM vào RAM.
  - Bộ đệm tải nhạc stream qua `ureq` giới hạn dung lượng chặt chẽ theo cơ chế **LRU** trong `Cache/audio/`.
  - 4 kênh âm thanh nền (*Mưa, Quán cà phê, Lò sưởi, Rừng cây*) được tổng hợp thủ tục thời gian thực (procedural DSP) với mức chiếm dụng RAM tĩnh gần như bằng **0 KB**.
- **Event-driven 1Hz Repaint (0% CPU khi nhàn rỗi)**: Giao diện chỉ vẽ lại khi có tương tác chuột/bàn phím; chỉ gọi `request_repaint_after(1s)` khi đồng hồ Pomodoro đang đếm hoặc nhạc đang phát.
- **Zero-Clone UI Caching & Lazy Markdown**:
  - Bộ đếm phiên bản `WorkspaceRevisions` giúp các màn hình Eisenhower, Flashcards, Bảng điểm và Ghi chú chỉ tính toán lại chỉ mục khi dữ liệu thực sự thay đổi (không clone danh sách mỗi frame).
  - Nội dung `.md` chỉ được nạp khi mở ghi chú và tự động giải phóng bộ đệm (`clear` + `shrink_to_fit`) khi chuyển tab hoặc đóng file.
- **Cấu hình biên dịch `[profile.release]` tối đa hóa thu gọn binary**:
  ```toml
  [profile.release]
  opt-level = "z"
  lto = "fat"
  codegen-units = 1
  panic = "abort"
  strip = "symbols"
  ```

---

## 2. Tính năng nổi bật

- **Tổng quan (Dashboard) & Quick Add (`Cmd+K`)**: Lời chào theo khung giờ Việt Nam, thẻ thống kê KPI trong ngày, danh sách việc ưu tiên kèm nút chạy nhanh Pomodoro `▶`, bảng **Sticky Notes** và chế độ tập trung tối đa **Zen Mode** (ẩn thanh bên).
- **Ma trận Eisenhower 2x2 + Pomodoro**:
  - Phân loại công việc trực quan vào 4 góc phần tư **Q1–Q4** (kéo-thả hoặc bấm phím tắt `1..4`).
  - **Tự động phát hiện khẩn cấp (Auto-Urgency)**: Cảnh báo các công việc **Q2** sắp đến hạn trong vòng 48 giờ hoặc quá hạn để đẩy lên **Q1** chỉ với 1 cú nhấp.
  - Tự động đẩy công việc đã hoàn thành xuống cuối mỗi ô; gắn trực tiếp phiên Pomodoro 25/5/15 phút với từng đầu việc, thống kê biểu đồ 7 ngày tập trung và tự động fade-out nhạc Lo-fi khi hết giờ.
- **Ghi chú Hàng ngày (Daily Notes) & Ghi chú Môn học (Subject Notes)**:
  - Lịch mini đánh dấu ngày có ghi chú, danh sách ảo hóa (`show_rows`) mượt mà với hàng nghìn ghi chú.
  - Ba chế độ **Soạn thảo / Chia đôi / Xem trước Markdown** (`pulldown-cmark`), lưu nguyên tử tức thì (`Cmd+S`).
  - Tính năng **"Tạo nhanh Flashcard"** ngay từ đoạn văn bản đang bôi đen trong trình soạn thảo.
- **Quản lý Môn học & Thư viện Tài liệu (Subjects & Files)**:
  - Khi tạo môn học mới, hệ thống tự động sinh slug tiếng Việt chuẩn và khởi tạo **7 thư mục con tiêu chuẩn** trong `Library/<slug>/`.
  - Hỗ trợ kéo-thả tệp từ macOS vào thư viện (sao chép vào `Library/` hoặc giữ liên kết ngoài), lọc theo trạng thái đọc, mở trực tiếp hoặc hiển thị trong Finder, và chuyển an toàn vào `Trash/` thay vì xóa vĩnh viễn.
- **Thời khóa biểu (Timetable)**: Lưới lịch học Thứ 2 – Chủ nhật trực quan theo ca học, phòng học, giảng viên và màu sắc môn học.
- **Flashcards Lặp lại Ngắt quãng (SM-2 & FSRS)**:
  - Chuyển đổi linh hoạt giữa thuật toán cổ điển **SM-2** (tương thích hoàn toàn với dữ liệu cũ) và **FSRS** hiện đại (mục tiêu ghi nhớ 90%).
  - Hiển thị trước khoảng ngày ôn tập kế tiếp cho cả 4 mức đánh giá `Again / Hard / Good / Easy` (hỗ trợ phím `Space` để lật thẻ và `1..4` để chấm mức độ nhớ).
- **Bảng điểm & Tính GPA (Grades)**:
  - Tự động tính điểm trung bình từng môn, GPA học kỳ và GPA tích lũy trên **thang 10**, **thang 4 chuẩn đại học Việt Nam** và **điểm chữ (`A` → `F`)**.
  - Hỗ trợ cả trọng số thập phân (`0.1 / 0.3 / 0.6`), phần trăm (`10 / 30 / 60`), thang điểm cột tùy chỉnh và tùy chọn miễn tính GPA (ví dụ: Giáo dục thể chất).
- **Trình phát Lo-fi & 4-Channel Ambient Mixer**:
  - Điều khiển nhạc Lo-fi (quét thư mục nhạc cá nhân hoặc stream URL) ngay trên thanh Topbar, kết hợp bộ trộn độc lập 4 kênh âm thanh nền (*Rain, Cafe, Fireplace, Forest*) và nút **"Dọn cache nhạc"** 1 chạm trong Cài đặt.
- **Giao diện Sáng / Tối / Tự động (18:00 – 06:00)**: Bảng màu *Warm Paper & Matcha* (Light) dịu mắt ban ngày và *Midnight Café* (Dark) ấm áp ban đêm.

---

## 3. Cấu trúc lưu trữ một thư mục duy nhất (`/Users/thanhpc/CorgiStudy/`)

Mọi dữ liệu người dùng nằm gọn trong một thư mục gốc duy nhất (mặc định `~/CorgiStudy` tức `/Users/thanhpc/CorgiStudy/`, có thể đổi trong phần Cài đặt):

```text
/Users/thanhpc/CorgiStudy/
├── AppData/
│   ├── subjects.json       # Danh sách môn học & học kỳ
│   ├── tasks.json          # Công việc Eisenhower Q1–Q4 & tiến độ Pomodoro
│   ├── notes-index.json    # Chỉ mục metadata ghi chú (nội dung .md nạp lười)
│   ├── sticky-notes.json   # Ghi chú dán nhanh trên Dashboard
│   ├── files.json          # Chỉ mục tài liệu học tập & trạng thái đọc
│   ├── flashcards.json     # Thẻ ghi nhớ (hỗ trợ cả SM-2 & trạng thái FSRS)
│   ├── grades.json         # Bảng điểm theo học kỳ & cấu hình tín chỉ
│   ├── timetable.json      # Thời khóa biểu trong tuần
│   ├── pomodoro.json       # Lịch sử & tổng số phút tập trung Pomodoro
│   └── settings.json       # Giao diện, cỡ chữ, thuật toán SRS, preset âm thanh
├── Notes/
│   ├── Daily/              # Ghi chú hàng ngày (YYYY-MM-DD.md)
│   └── Subject_Notes/      # Ghi chú chuyên sâu theo từng môn học (*.md)
├── Library/
│   └── <subject-slug>/     # 7 thư mục con tự động tạo cho mỗi môn:
│       ├── 01_Tai_lieu/
│       ├── 02_Bai_tap/
│       ├── 03_De_thi/
│       ├── 04_Hinh_anh/
│       ├── 05_Media/
│       ├── 06_Ghi_chu/
│       └── 99_Khac/
├── Trash/                  # Thùng rác nội bộ an toàn khi xóa ghi chú / tài liệu
├── Backups/                # Các bản sao lưu nén Deflate (CorgiBackup_*.zip)
└── Cache/
    └── audio/              # Bộ đệm nhạc stream giới hạn LRU (không đưa vào file backup)
```

- **An toàn dữ liệu tuyệt đối**: Mọi thao tác lưu JSON và Markdown đều ghi qua tệp tạm cùng thư mục rồi `rename` nguyên tử (atomic write), đồng thời bảo toàn 100% các trường JSON mở rộng/tương lai nhờ `#[serde(flatten)]`.

---

## 4. Kiến trúc Workspace

Dự án được chia thành 4 crate độc lập trong `crates/`:

| Crate | Vai trò |
| :--- | :--- |
| `crates/corgi-core` | Mô hình dữ liệu `serde`, quản lý `Workspace` nguyên tử, logic Eisenhower, thuật toán SM-2 & FSRS, tính GPA và sao lưu/khôi phục `.zip` (chống ZipSlip). |
| `crates/corgi-ui` | Hệ thống thiết kế `egui` tùy biến (Warm Paper & Matcha / Midnight Café), bộ font tiếng Việt subset nhúng sẵn và các widget tái sử dụng. |
| `crates/corgi-audio` | Luồng phát nhạc nền độc lập (`rodio`/`symphonia`), trình tạo âm thanh môi trường 4 kênh thời gian thực, fade-out Pomodoro và LRU audio cache. |
| `crates/corgi-app` | Ứng dụng desktop `eframe` (`glow`) kết nối toàn bộ trạng thái, thanh công cụ Topbar, Sidebar, Quick Add và 10 màn hình chức năng. |

---

## 5. Hướng dẫn chạy & phát triển cục bộ (Local Development)

Yêu cầu: **macOS** và **Rust `1.81.0` trở lên** (`cargo`, `rustc`, `clippy`).

```bash
# Di chuyển vào thư mục dự án Rust
cd "/Users/thanhpc/app học tập/corgi-study-rust"

# 1. Chạy toàn bộ bộ kiểm thử đơn vị & kiểm thử tích hợp E2E
cargo test --workspace

# 2. Kiểm tra chất lượng mã nguồn với Clippy (không cho phép bất kỳ cảnh báo nào)
cargo clippy --workspace --all-targets -- -D warnings

# 3. Chạy trực tiếp ứng dụng ở chế độ tối ưu hóa Release
cargo run --release -p corgi-app
```

> **Lưu ý**: Trong quá trình phát triển cục bộ, chỉ chạy trực tiếp bằng `cargo run --release -p corgi-app` (hoặc binary `target/release/corgi-app`), **không** đóng gói `.app` thủ công trong workspace để giữ thư mục mã nguồn luôn gọn sạch.

---

## 6. Đóng gói đa nền tảng (macOS, Linux, Windows) qua GitHub Actions

Việc biên dịch và đóng gói bộ cài đặt cho cả 3 hệ điều hành được tự động hóa hoàn toàn trên **GitHub Actions** tại [`.github/workflows/release.yml`](.github/workflows/release.yml):

1. **Tự động kiểm thử CI (`ci` job)**: Kích hoạt trên mọi `push` vào nhánh `main` và mọi `pull_request`, thực thi `cargo test --workspace` và `cargo clippy --workspace --all-targets -- -D warnings`.
2. **Đóng gói & Phát hành đa nền tảng (`build-macos`, `build-linux`, `build-windows` → `publish-release`)**:
   - **macOS (`macos-latest`)**: `CorgiStudy-macOS-arm64.dmg` (bộ cài kéo-thả vào `/Applications`, ký ad-hoc) và `CorgiStudy-macOS-arm64.zip` kèm `.sha256`.
   - **Linux (`ubuntu-latest`)**: `CorgiStudy_<version>_amd64.deb` (`/usr/bin/corgistudy` + `.desktop` launcher) và `CorgiStudy-Linux-x86_64.tar.gz` kèm `.sha256`.
   - **Windows (`windows-latest`)**: `CorgiStudy-Windows-x86_64-Setup.exe` (bộ cài Inno Setup chuẩn GUI không cần quyền Admin) và `CorgiStudy-Windows-x86_64.zip` kèm `.sha256`.
   - **Phát hành theo phiên bản (Tag)**:
     ```bash
     git tag v0.1.0
     git push origin v0.1.0
     ```
   - **Chạy thủ công (`workflow_dispatch`)**: Mở tab **Actions → CI & Multi-Platform Release → Run workflow** trên GitHub để tải trực tiếp gói cài đặt từ mục **Artifacts**.
