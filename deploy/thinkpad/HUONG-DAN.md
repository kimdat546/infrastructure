# ThinkPad E480 · Bản thử Linux x86-64

Đối chiếu SHA-256 của gói với giá trị nhận qua kênh tin cậy trước khi giải nén. Tại thư mục vừa giải nén, dùng tài khoản thường trên ThinkPad.

```sh
./install.sh check
```

Bước này kiểm tra các tệp, đọc chỉ số một lần trong khoảng một giây rồi thoát. Không cài service, không tạo khóa và không gửi dữ liệu. Dung lượng tính theo byte, CPU tính theo phần trăm nhân 100. Nếu thất bại, dừng và kiểm tra kiến trúc máy, đồng hồ, quyền chạy file và thư mục /proc.

## Sau khi duyệt cài thử

Chỉ thực hiện khi đã có kế hoạch bảo quản khóa, địa chỉ nhận đã được xác minh và chủ máy duyệt cài. Trên Mac có Node 24, tại thư mục gói, tạo khóa ký phát hành một lần bên ngoài repo. Giữ tệp bí mật ở máy quản trị và sao lưu an toàn. Không gửi khóa riêng qua chat hoặc sao chép sang ThinkPad.

```sh
node release.ts init "$HOME/.infra-release.key"
```

Lệnh in ra khóa **công khai** 64 ký tự hex. Để xem lại, thay init bằng public. Trên ThinkPad, thay PUBLIC_HEX bằng chuỗi công khai này.

```sh
sudo ./install.sh install PUBLIC_HEX
```

Trình cài giới hạn ở máy Debian tên thinkpad-e480. Nó tạo một khóa thiết bị riêng, in khóa công khai của thiết bị để đăng ký vào THINKPAD_KEY và giữ timer tắt. Không chia sẻ /etc/infra-pilot/device.key. Không chạy lại để ghi đè cài đặt cũ.

## Sau khi đăng ký

Chỉ khi Worker, D1, chứng chỉ HTTPS và quyền truy cập đã được kiểm tra, chủ máy mới bật một lần thử. Lệnh này gửi chỉ số thật tới telemetry.hypercoding.dev.

```sh
sudo touch /etc/infra-pilot/enrolled
sudo systemctl start infra-pilot.service
sudo journalctl -u infra-pilot.service -n 10 --no-pager
```

Cần thấy accepted và đối chiếu mẫu mới trên Machines cùng sự kiện trên Activity. Service kết thúc không đủ để xác nhận Cloudflare đã nhận. Nếu chưa có xác nhận, giữ timer tắt. Khi đã duyệt chạy định kỳ, dùng sudo systemctl enable --now infra-pilot.timer.

Tạm ngừng cập nhật bằng sudo touch /etc/infra-pilot/pause. Để dừng toàn bộ lịch, dùng sudo systemctl disable --now infra-pilot.timer và chờ lượt chạy hiện tại kết thúc. Không sửa Docker, Tailscale hay firewall. Việc đổi khóa ký, nâng cấp updater hoặc thay unit cần bảo trì riêng.
