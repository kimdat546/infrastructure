# Infrastructure Dashboard

Overview tiếng Việt, một trang trạng thái và ba trang máy riêng. Bản riêng tư chỉ đọc API qua Cloudflare Access. Bản demo dùng dữ liệu giả, không gọi provider hay cho phép chạy tác vụ. Xem [runbook](../../runbooks/PRIVATE_DASHBOARD.md).

- Overview: trạng thái tổng hợp, ba máy, Cloudflare hôm nay (ngày UTC bắt đầu 07:00 ICT), GitHub net và phút Actions, backup, CI và ngày hết hạn từ API services. Thiếu dữ liệu không được coi là bình thường. Net là số liệu usage nguồn đã báo, không phải hóa đơn đã quyết toán.
- Máy: Mac, ThinkPad E480 và VPS; chi tiết mẫu mới nhất, lịch sử 24 giờ / 7 ngày. RAM/disk cảnh báo từ 85%, đỏ từ 95%. Mac chỉ hiện mức thermal, không bịa nhiệt độ. VPS không có cảm biến thì ẩn.
- Cập nhật 5 phút khi trang hiện, giữ số cũ trong lúc tải hoặc mất kết nối và ghi rõ trạng thái. Khi Access không hợp lệ, xóa số riêng tư. Dữ liệu billing vẫn có lease tối đa 15 phút.
- Vẫn dùng X-Infra-View: finops-v1, binding chủ và kỳ UTC hiện tại. API services tùy khả dụng; null là chưa rõ, không phải 0. Không thêm bằng chứng hoặc quyền ở máy chủ.

## Kiểm thử tại máy

```sh
bash apps/dashboard/prepare-demo.sh
cd apps/dashboard
npm ci --ignore-scripts --no-audit --no-fund
npm run check
npm run build
npx playwright install chromium
npm test
VITE_INFRA_PRIVATE=1 npm run build
INFRA_TEST_CAPTURE=docs/preview npx playwright test --config playwright.private.config.ts
```

Các ảnh preview dùng fixture và Chromium thật, không đăng nhập hoặc kết nối production. Mỗi trường hợp chụp desktop 1280 px, phone 390 px, sáng và tối. Các cổng CI còn kiểm tra origin đã ký, Worker Access/CSP, API hợp đồng và bộ giải mã billing.

Các bộ kiểm tra gallery/preview Rust-to-TS cũ vẫn chạy offline bằng `validate-gallery.sh` và `validate-preview.sh`; không đưa dữ liệu thật lên repo.

### Ảnh fixture

| Màn hình | Desktop sáng | Desktop tối | Phone sáng | Phone tối |
| --- | --- | --- | --- | --- |
| Tổng quan ổn | [1280](docs/preview/healthy-1280-light.png) | [1280](docs/preview/healthy-1280-dark.png) | [390](docs/preview/healthy-390-light.png) | [390](docs/preview/healthy-390-dark.png) |
| Tổng quan cảnh báo | [1280](docs/preview/warning-1280-light.png) | [1280](docs/preview/warning-1280-dark.png) | [390](docs/preview/warning-390-light.png) | [390](docs/preview/warning-390-dark.png) |
| Mac | [1280](docs/preview/mac-1280-light.png) | [1280](docs/preview/mac-1280-dark.png) | [390](docs/preview/mac-390-light.png) | [390](docs/preview/mac-390-dark.png) |
| ThinkPad | [1280](docs/preview/thinkpad-1280-light.png) | [1280](docs/preview/thinkpad-1280-dark.png) | [390](docs/preview/thinkpad-390-light.png) | [390](docs/preview/thinkpad-390-dark.png) |

Ảnh ghép để duyệt nhanh: [ổn](docs/preview/healthy-contact.jpg), [cảnh báo](docs/preview/warning-contact.jpg), [Mac](docs/preview/mac-contact.jpg), [ThinkPad](docs/preview/thinkpad-contact.jpg).
