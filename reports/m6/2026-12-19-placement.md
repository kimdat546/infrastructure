# M6 · Báo cáo đặt workload (2026-12-19)

Mục tiêu của chủ: tận dụng tối đa tài nguyên đã có, **không tăng chi phí** (USD 0 tiền mặt).
Mọi số liệu dưới đây được đọc **chỉ đọc** ngày 2026-12-19, khoảng 10:35–10:45 UTC.
Repo này public, nên ở đây chỉ có số tổng hợp: không có IP, tên container trên VPS hay dữ liệu thô.

**Giới hạn quan trọng:** lịch sử telemetry mới bắt đầu lúc 09:45 UTC hôm nay, nên mới có
khoảng 55 phút, tức 12–13 mẫu 5 phút cho mỗi máy. Đó là ảnh chụp lúc rảnh chứ chưa đại diện
cho tải thực tế, vì vậy mọi khuyến nghị dưới đây chỉ là **tạm thời** (`provisional: true`).

## Nguồn và cách đọc

| Nguồn | Cách đọc (chỉ đọc) | Trạng thái |
|---|---|---|
| D1 `infra-machines` · `machine_metrics` | `wrangler d1 execute --remote --json` chạy một câu SELECT tổng hợp (`infra placement query`) | quan sát qua API, 0 dòng ghi |
| ThinkPad E480 | `ssh thinkpad`: nproc, free, df, uptime, `docker ps` (tên/trạng thái), `systemctl … --state=running` | quan sát |
| VPS `azdigi` | `ssh -o BatchMode=yes`: nproc, free, df, uptime, đếm container | quan sát |
| VPS `dst` | `ssh -o BatchMode=yes` → `Operation timed out` | **unknown** |
| Mac | `sysctl`, `uptime`, `df` tại máy, cùng D1 | quan sát |
| Cloudflare | `wrangler d1 list`, `wrangler deployments list` | quan sát một phần |
| GitHub Actions | `gh run list -L 40` + `/actions/runs/{id}/timing` | quan sát qua API |

`infra finops cloudflare --live` không chạy được vì cần `CLOUDFLARE_BILLING_TOKEN`, mà token này không có trong môi trường. Không tạo token mới.

## Bảng tài nguyên

| Tài nguyên | Sức chứa | Mức dùng quan sát | Chi phí | Giới hạn / ghi chú |
|---|---|---|---|---|
| **Mac** (Apple M4) | 10 nhân (4P+6E), 24 GiB RAM, ổ 228 GiB | CPU TB 14 % (max 21,9), load1 TB 3,35 (max 4,05), RAM dùng TB 71,6 % / max 75,1 % (còn ≥ 5,98 GiB), swap 0, memory pressure normal, thermal nominal; **ổ trống tối thiểu 36 GB** | có sẵn, 0 tăng thêm | Chỉ bật khi chủ dùng (uptime 16,5 h); không có PSI/nhiệt độ trên macOS; ổ đĩa là giới hạn chính |
| **ThinkPad E480** (i5-8250U) | 8 luồng, 7,7 GiB RAM, swap 7,9 GiB, ổ 225 GiB | CPU TB 1,8 % (max 3,9), load1 TB 0,16, RAM dùng max 46,7 % (còn ≥ 4,09 GiB), swap 0, PSI cpu TB 0,21 %, PSI mem/io 0, nhiệt TB 41,3 °C / max 48 °C, ổ trống 199–213 GB | điện nhà (cố định, chủ trả sẵn) | Đang chạy Dify (15 container) + AdGuard Home, tailscaled, earlyoom, ups-guard; bật liên tục (uptime 20,7 h). Inventory ghi `heavy_builds_allowed: false` |
| **VPS azdigi** | 4 vCPU, 3,8 GiB RAM, swap 4 GiB, ổ 36 GB | load 0,10/0,18/0,27, RAM còn 1,4 GiB, **swap đang dùng 1,2 GiB**, ổ dùng 63 % (còn 13 GB); 26 container (stack Coolify, Headscale/DERP, các app khác) | chi phí VPS cố định, đã trả (số tiền **unknown** trong repo) | Thiếu RAM rõ rệt; uptime 72 ngày |
| **VPS dst** | unknown | unknown (SSH timeout) | unknown | Cần chủ kiểm tra quyền truy cập |
| **Cloudflare Workers** (Free, chủ báo) | Free: 100 000 request/ngày, CPU 10 ms/lần gọi, **5 cron trigger** (theo tài liệu CF, chưa đọc lại hôm nay) | Worker infra: `infra-dashboard` (10 bản triển khai, mới nhất 09:32 UTC), `infra-telemetry` (5, mới nhất 09:46), `infra-mcp-dev` (10, 17/12). Telemetry ≈ 2 máy × 288 mẫu = **~576 request/ngày**. **Cron 5/5 đã dùng** (runbook MACHINE_TELEMETRY, 2026-12-19; hôm nay chưa đọc lại) | 0 | Chưa đọc tổng số Worker và số request thật vì không có token analytics |
| **Cloudflare D1** | Free: 5 GB, 5 triệu dòng đọc/ngày, 100 000 dòng ghi/ngày (theo tài liệu CF) | 8 DB, tổng **~30,2 MB** (`infra-machines` 45 KB); một truy vấn tổng hợp đọc 35 dòng | 0 | Số dòng ghi/ngày của telemetry là **ước tính**: vài nghìn, dưới 5 % hạn mức. Chưa đọc analytics |
| **Cloudflare R2** | gói R2 Paid ($0 subscription, PAYGO) | chưa đọc hôm nay | phải trả khi vượt mức free | Không đặt workload mới lên R2 khi chưa có số đo usage |
| **GitHub Actions** | Repo **public** (API: `visibility: public`) nên runner chuẩn GitHub-hosted miễn phí; tối đa 6 h/job | 40 run (08:06–10:38 UTC hôm nay): CI 33 run, tổng 49,0 phút wall, TB 1,5, max 2,0; M3 probe 6 run, 2,2 phút; ThinkPad agent release 1 run, 0,8 phút. **billable_ms = 0 cho cả 40 run** | 0 | Log là **public**, nên job không được in dữ liệu riêng. Chỉ dùng job đã review (`policies/jobs.json`) |

Số trên là thời gian wall-clock của từng run (`run_duration_ms`), không phải tổng phút của từng job.

## Workload hiện tại ở đâu

- **Mac:** phát triển tương tác (editor, agent, build Rust/Node cục bộ), OrbStack, gửi telemetry 5 phút một lần (LaunchAgent).
- **ThinkPad:** Dify, AdGuard Home, telemetry agent; chạy 24/7 qua tailnet.
- **azdigi:** Coolify (proxy/sentinel), Headscale + DERP, kho mật khẩu và ~20 app/container khác.
- **Cloudflare:** dashboard riêng `infra.hypercoding.dev`, telemetry ingress + D1, MCP dev (chưa bật), các D1 của dự án khác, 5 cron.
- **GitHub Actions:** CI (rust, dashboard, edge), job M3 đã review (`m3-probe`), release agent ThinkPad.

## Khuyến nghị cụ thể

Tạo bằng `infra placement report --metrics <wrangler json> --github-public` cộng với số liệu SSH và Cloudflare ở trên.

1. **Build/test, kể cả build dài (Rust release, Wasm, Playwright), chạy trên GitHub Actions.** Hôm nay 0 ms billable, không tốn tài nguyên máy nhà. Điều kiện: repo vẫn public, job nằm trong allowlist, log không chứa dữ liệu riêng. Nếu repo chuyển private thì mặc định **chặn** (`unknown`) cho tới khi kiểm chứng được hạn mức.
2. **Dịch vụ nhẹ cần chạy liên tục và việc định kỳ chạy trên ThinkPad.** Áp lực thấp, còn ≥ 4 GiB RAM và 8 luồng gần như rảnh. Ngân sách đề xuất: thêm **≤ 1,5 GiB RAM** để vẫn còn ≥ 2,5 GiB cho Dify lúc cao điểm, đặt giới hạn bộ nhớ/CPU cho container, không build nặng (inventory `heavy_builds_allowed: false`). Không đụng Dify/AdGuard.
3. **Lịch định kỳ mới: dùng systemd timer trên ThinkPad, không thêm cron Cloudflare** vì đã dùng 5/5. Cron của GitHub Actions cũng cần một quyết định được ghi log (AGENTS.md).
4. **Endpoint HTTP/edge nhẹ và state nhỏ: dùng Cloudflare Workers + D1 Free.** Telemetry chỉ dùng khoảng 0,6 % hạn mức request/ngày, D1 dùng khoảng 0,6 % dung lượng. Không dùng R2 hay sản phẩm trả phí.
5. **Mac chỉ dùng khi chủ đang mở máy; không đặt dịch vụ luôn bật trên Mac.** Áp lực **trung bình**: RAM max 75 %, ổ trống chỉ còn 36 GB. Tránh image Docker hay cache build lớn trên Mac; build nặng chuyển sang Actions.
6. **Không thêm workload lên azdigi.** RAM còn 1,4 GiB và swap đã dùng 1,2 GiB. Nên xem lại các container trên đó để giảm tải, nhưng việc này do chủ quyết, agent không đụng tới.
7. **dst: unknown.** Chưa đặt gì cho tới khi chủ xác nhận truy cập được và cho biết vai trò.

## Rủi ro và điều chưa biết

- Cửa sổ quan sát chỉ khoảng 55 phút, lúc máy rảnh. Cần **ít nhất 1 ngày** (288 mẫu), tốt nhất 7 ngày, trước khi chấp nhận M6 thật. Sau đó chạy lại `infra placement report`.
- Trên macOS không có PSI và nhiệt độ CPU. Mac chỉ có memory pressure, thermal state và giới hạn CPU, và các tín hiệu này đều ở mức bình thường.
- Chưa đọc lại số request Workers, số dòng ghi D1 và usage R2. Số cron 5/5 lấy từ runbook ngày 2026-12-19, hôm nay chưa đọc lại. Hạn mức Free lấy theo tài liệu Cloudflare chứ không phải từ API billing.
- Billing GitHub (M2) vẫn **Unknown** vì credential bị từ chối. Việc Actions miễn phí dựa vào trạng thái public của repo và `billable_ms = 0`, không phải hóa đơn.
- ThinkPad là laptop: điện, pin và UPS (`ups-guard`) đều là rủi ro sẵn có. Lỗi phần cứng sẽ làm sập cả Dify/AdGuard lẫn mọi dịch vụ mới đặt trên đó. Chưa có bằng chứng khôi phục (mục 2 của checklist M6).
- Chi phí VPS azdigi/dst là chi phí cố định, số tiền chưa có trong repo.
- Báo cáo này **không** cấp phép đặt hay triển khai gì. Pilot đặt workload vẫn theo checklist M6 và chính sách tự động trong AGENTS.md.

## Tái lập

```sh
cargo build --locked -p infra-finops-json --bin infra
B=target/debug/infra
Q=$($B placement query | jq -r .query)
npx wrangler d1 execute infra-machines --remote --json --command "$Q" > .local/m6/agg.json
$B placement report --metrics .local/m6/agg.json --github-public
```
