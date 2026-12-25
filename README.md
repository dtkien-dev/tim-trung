# Tìm file trùng lặp

**Mục tiêu:** quét một folder và liệt kê các file có nội dung giống hệt nhau.

**Học được:** duyệt folder, iterator, `HashMap`, hash, đa luồng.

**Folder code:** `~/source-code/tim-trung`

**Thư viện:** `blake3` để hash.

## Cách dùng

```text
tim-trung ~/Downloads
```

## Các bước

1. Duyệt folder bằng `std::fs`, không đi theo symlink để tránh lặp vô hạn.
2. Nhóm file theo kích thước. File có kích thước duy nhất chắc chắn không trùng, bỏ qua.
3. Hash từng file còn lại theo từng khối, không nạp cả file vào RAM.
4. In từng nhóm trùng và dung lượng có thể tiết kiệm.
5. Chia việc hash cho nhiều luồng bằng `std::thread::scope`, đo thời gian trước và sau.

## Kiểm tra

- Hai file cùng kích thước nhưng khác nội dung không bị báo trùng.
- File không có quyền đọc thì báo ra stderr và quét tiếp.
- Kết quả một luồng và nhiều luồng giống nhau.

**Chưa làm:** xóa file. Công cụ chỉ liệt kê, để không thể làm mất dữ liệu.
