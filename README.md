# Tìm file trùng lặp

Công cụ dòng lệnh quét một folder và liệt kê các file có nội dung giống hệt nhau, nhóm tốn chỗ nhất lên đầu. Chỉ liệt kê, không xóa hay sửa file nào.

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

Chỗ nào không đọc được thì báo ra stderr, các file khác vẫn được quét. Khi đó mã thoát là 1.

## Cách hoạt động

1. Duyệt folder, không đi theo symlink.
2. Nhóm file theo kích thước. File có kích thước duy nhất chắc chắn không trùng nên không cần đọc.
3. Hash các file còn lại bằng BLAKE3, chia cho nhiều luồng, đọc từng khối nhỏ.
4. File cùng kích thước và cùng hash là một nhóm trùng.

File rỗng được bỏ qua. Hard link được tính là một file.

## Tốc độ

41 file, tổng khoảng 1 GB, máy Mac ARM 10 nhân, dữ liệu đã có sẵn trong bộ nhớ đệm:

| Số luồng | Thời gian |
|---|---|
| 1 | 0,45 giây |
| 10 | 0,07 giây |

Lần đọc đầu tiên từ ổ đĩa chậm hơn và chênh lệch ít hơn.

## Giới hạn

- File chỉ nằm trên iCloud có thể bị tải về máy khi được đọc.
- Bản sao do Finder tạo trên APFS có thể dùng chung chỗ trên đĩa, nên dung lượng tiết kiệm thật có thể thấp hơn con số in ra.

## Test

`cargo test`
