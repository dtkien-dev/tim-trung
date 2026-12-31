# Tìm file trùng lặp

Công cụ dòng lệnh quét một folder và liệt kê các file có nội dung giống hệt nhau, nhóm tốn chỗ nhất lên đầu. Mặc định chỉ liệt kê, không xóa hay sửa file nào.

Đây là dự án học Rust: duyệt folder, iterator, `HashMap`, hash và đa luồng.

## Dùng thử

Đã thử với Rust 1.101 trên macOS. Không chạy trên Windows.

```sh
cargo install --path .
tim-trung ~/Downloads
```

```text
2 file giống nhau, mỗi file 25.0 MB:
  /Users/an/Downloads/anh.zip
  /Users/an/Downloads/anh (1).zip

1 nhóm trùng, có thể tiết kiệm 25.0 MB
```

Tùy chọn:

- `--min-size 5MB`: bỏ qua file nhỏ hơn 5 MB. Nhận số byte hoặc đơn vị KB, MB, GB.
- `--trash`: với từng nhóm, hỏi giữ file số mấy rồi chuyển các file còn lại vào Thùng rác. Nhấn Enter để bỏ qua nhóm, Ctrl-D để dừng. Cần macOS 15 trở lên.

Trước khi chuyển, nội dung được so lại với file giữ lại. File đã thay đổi thì không bị đụng tới.

Chỗ nào không đọc được thì báo ra stderr, các file khác vẫn được quét. Khi đó mã thoát là 1. Có file không chuyển được vào Thùng rác thì mã thoát cũng là 1.

## Cách hoạt động

1. Duyệt folder, không đi theo symlink.
2. Nhóm file theo kích thước. File có kích thước duy nhất chắc chắn không trùng nên không cần đọc.
3. Hash 16 KB đầu của các file còn lại bằng BLAKE3, chia cho nhiều luồng, để loại sớm các file khác nhau.
4. Hash toàn bộ những file vẫn còn giống nhau, đọc từng khối nhỏ.
5. File cùng kích thước và cùng hash là một nhóm trùng.

File rỗng được bỏ qua. Hard link được tính là một file.

## Tốc độ

41 file, tổng khoảng 1 GB, máy Mac ARM 10 nhân, dữ liệu đã có sẵn trong bộ nhớ đệm:

| Số luồng | Thời gian |
|---|---|
| 1 | 0,45 giây |
| 10 | 0,07 giây |

Hash trước 16 KB đầu giúp ích khi nhiều file cùng kích thước nhưng khác nội dung: 20 file 50 MB như vậy giảm từ 0,08 giây xuống dưới 0,01 giây. Nếu các file trùng thật thì tốc độ gần như không đổi.

Lần đọc đầu tiên từ ổ đĩa chậm hơn và chênh lệch ít hơn.

## Giới hạn

- File chỉ nằm trên iCloud được bỏ qua để không bị tải về máy, nên bản trùng của chúng không được liệt kê.
- Không nên dùng `--trash` cho file bên trong ứng dụng, `.git` hay `node_modules`: các bản trùng ở đó thường đều cần thiết.
- Bản sao do Finder tạo trên APFS có thể dùng chung chỗ trên đĩa, nên dung lượng tiết kiệm thật có thể thấp hơn con số in ra.

## Test

`cargo test`
