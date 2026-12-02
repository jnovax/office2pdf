# office2pdf-api

HTTP API convert file Office (**DOCX / XLSX / PPTX**) sang **PDF**, viết bằng Rust,
dùng thư viện [`office2pdf` 0.9.1](https://lib.rs/crates/office2pdf) (pure Rust,
engine render Typst). Không cần LibreOffice, Chromium hay Docker — chạy bằng
1 binary duy nhất.

## Chạy

Yêu cầu: Rust bản mới (edition 2024, nên dùng stable mới nhất).

```bash
cargo run --release
# mặc định nghe tại http://localhost:3000, đổi cổng: PORT=8080 cargo run --release
# cấu hình giới hạn multipart trong .env: MAX_UPLOAD_MIB=10
```

## Endpoints

| Method | Đường dẫn | Mô tả |
| ------ | --------- | ----- |
| `GET` | `/health` | `{"status":"ok","formats":["docx","xlsx","pptx"]}` |
| `GET` | `/` | Form upload HTML để test nhanh bằng trình duyệt |
| `POST` | `/convert` | Multipart field `file` (`.docx` / `.xlsx` / `.pptx`, multipart tối đa 10 MiB theo mặc định), trả về file PDF (`Content-Disposition: attachment`) |

Query tùy chọn: `?paper=a4|letter|legal&landscape=true&pdf_a=true&include_hidden_slides=true&sheets=Sheet1,Summary&slides=1-5&xlsx_ui_script=latin` — bỏ trống thì giữ mặc định của file gốc.

## Test nhanh

```bash
# Kiểm tra server sống
curl http://localhost:3000/health

# Convert file mẫu kèm trong repo (docx thật, tạo sẵn để test)
curl -F "file=@examples/sample.docx" http://localhost:3000/convert -o out.pdf

# Convert file của anh, ép khổ A4, xoay ngang, xuất PDF/A
curl -F "file=@bao-cao.docx" "http://localhost:3000/convert?paper=a4&landscape=true&pdf_a=true" -o bao-cao.pdf

# PPTX: chỉ lấy slide 1-5; XLSX: chỉ lấy 2 sheet
curl -F "file=@thuyet-trinh.pptx" "http://localhost:3000/convert?slides=1-5" -o thuyet-trinh.pdf
curl -F "file=@bang.xlsx" "http://localhost:3000/convert?sheets=Sheet1,Summary" -o bang.pdf
```

Mở `http://localhost:3000` trên trình duyệt cũng convert được bằng form upload.

## Kiểm thử

```bash
cargo test --locked  # gồm kiểm tra HTTP DOCX/XLSX/PPTX, lỗi đầu vào và upload bị treo
# Khi server đang chạy, kiểm tra cả bố cục PDF qua HTTP (Python 3, curl, Poppler)
python3 tests/agreement_http.py http://localhost:3000
```

Tệp hồi quy là `examples/mau-bien-ban-thoa-thuan.docx`. Bản đối chiếu xuất từ LibreOffice có 2 trang A4. Bảng phí nằm ở trang 1, phần ký nằm ở trang 2. Bốn dòng chấm dài trong bảng Bên A bắt đầu ở 201,9 pt và kết thúc ở 533,4 pt tính từ mép trái. Bộ test bố cục dùng phông Liberation Serif giống môi trường đối chiếu.

## Cách API chuyển đổi

API đọc trường multipart `file`, xác định định dạng theo tên, rồi gọi `office2pdf::convert_bytes` trên blocking thread. Giới hạn mặc định 10 MiB áp dụng cho toàn bộ multipart request, bao gồm phần header và các field. Có thể đổi bằng `MAX_UPLOAD_MIB` trong `.env` (ví dụ `MAX_UPLOAD_MIB=50`); biến môi trường của tiến trình được ưu tiên. Giá trị phải là số nguyên dương. Số tác vụ đồng thời tối đa bằng số CPU mà tiến trình sử dụng được, giới hạn ở 4. API trả 503 khi hết chỗ và ghi cảnh báo từ bộ chuyển đổi vào log. Thời gian đọc toàn bộ multipart tối đa 30 giây; nếu quá hạn, API trả 408 và giải phóng lượt xử lý.

Các lỗi đầu vào trả JSON có trường `error`. Thiếu file hoặc query không hợp lệ trả 400, upload quá thời gian trả 408, request vượt giới hạn khi đọc trả 413, sai đuôi trả 415 và lỗi chuyển đổi trả 422.

## Bản vá bố cục DOCX

Dự án dùng mã nguồn `office2pdf` 0.9.1 trong `vendor/office2pdf`. Bộ đọc giữ các cột bị bỏ trống ở đầu và cuối hàng (`w:gridBefore`, `w:gridAfter`), các ô gộp và thụt lề bảng (`w:tblInd`). Khi canh bảng sang trái, bộ kết xuất tính điểm bắt đầu theo chế độ tương thích được khai báo trong DOCX. Các bảng tính, bản trình chiếu và bảng Word có căn giữa/phải giữ cách định vị tương ứng.
