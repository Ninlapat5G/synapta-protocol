<p align="center"><img src="docs/assets/synapta-logo.png" alt="Synapta Protocol" width="320"></p>

# Synapta Protocol

Protocol ให้ node หลายเครื่องค้นพบกัน ประกาศความสามารถ เลือกเครื่องที่จะทำงาน และส่งงาน / เรียก tool ข้ามเครื่องได้โดยตรง
ไม่มี server กลาง เขียนด้วย Rust + Tokio

> สถานะ **v0.0.6 — Proof of Concept** เปิดทดสอบ TCP ข้ามเครื่องได้ด้วย `[network]` ส่วน Lab ใช้เครือข่ายจำลอง
> v0.0.6 อ่าน CPU/RAM จากเครื่องจริงได้ (`[resources] source = "host"`) และส่งงานต่อให้โปรแกรมบนเครื่องเดียวกันได้
> (`[[capabilities]] forward = {...}`) ซึ่ง SynaptaOS ใช้ให้ซินรับงานจากเครื่องอื่น
> ข้อจำกัดทั้งหมดอยู่ที่ [`docs/roadmap.md`](docs/roadmap.md)

## แนวคิด

- **P2P** — ทุก node มี registry ของตัวเอง ไม่มีศูนย์กลางที่ต้องผ่าน
- **ประกาศความสามารถ** — node บอกว่าทำอะไรได้ (`math.add`, `test.execute`, …) และมีทรัพยากรเท่าไร
- **เลือกเครื่องด้วยกฎ ไม่ใช่ LLM** — policy ตายตัว อธิบายได้ทุกครั้งว่าทำไมเลือก/ไม่เลือกเครื่องไหน
- **เจาะจงเครื่องได้** — ระบุ `target` แล้วงานไปเครื่องนั้นเท่านั้น ถ้าไม่พร้อมได้ error ไม่แอบส่งไปเครื่องอื่น
- **UTCP** — agent ที่ใช้ UTCP client เรียก tool ของเครื่องอื่นผ่าน node ใกล้ตัวได้ (ทดสอบกับ SDK ทางการแล้ว)
- **ไม่ผูกกับ runtime ใด** — Syn-Script, Claude Code หรือ agent อื่นต่อเข้ามาเป็น executor ตัวหนึ่ง

## เปิด Synapta Lab

แตก zip แล้วเปิด `Start-Lab.cmd` เข้า `http://127.0.0.1:7878/` จากเครื่องนี้
หรือ `http://<IP Tailscale ของเครื่องนี้>:7878/` จากมือถือ เว็บฟังเฉพาะ loopback และ IP Tailscale ของเครื่องนี้
โหมด Simulation เปิดใช้ได้จาก URL โดยไม่ต้องลงชื่อเข้าใช้ ปิดหน้าต่างโปรแกรมเพื่อหยุด
เลือก **Language / ภาษา** ที่แถบด้านบนเพื่อสลับไทยกับอังกฤษ Lab จำค่าที่เลือกไว้ในเบราว์เซอร์
ทั้งสองภาษาใช้ Noto Sans Thai จาก Google Fonts ซึ่งฝังมากับ Lab

เปิดแบบไม่มีหน้าต่าง: `Start-Lab-Hidden.cmd` · ปิด: `Stop-Lab.cmd`
agent สั่งงานผ่าน HTTP ได้ — ดู [`docs/agent-guide.md`](docs/agent-guide.md)

หน้า Scenarios สร้างวงเครือข่ายได้ หน้า Call ส่งงาน เลือกปลายทาง และดูเหตุผลของ routing
Simulation ใช้ full duplex หนึ่งสายต่อคู่ ในแท็บ **Network** เปิด **Show live links between nodes** เพื่อดูสายบนผัง และดูจำนวนสายกับจำนวนทิศทางที่พร้อมส่งคำขอ
ในแท็บ **Call** เลือก **From** กับ **Target** ที่เชื่อมตรงกัน แล้วกด **Invoke both ways** เพื่อส่งคำขอสองทางพร้อมกันและดูผลของแต่ละทาง
ใช้ `synapta-lab --separate-connections` เมื่อต้องการรันเปรียบเทียบกับแบบสองสาย
ดู trace แบบสดหรือเล่นย้อนหลัง ตัดสาย ดับ node และบันทึก/โหลดผังได้
ผังบันทึกอัตโนมัติใน `lab-topology.json` และโหลดกลับเมื่อเปิดใหม่ ส่วนงานที่ค้างและ trace ในหน้าเว็บไม่คงอยู่; trace ที่บันทึกลงไฟล์แยกยังอ่านได้ การเล่นย้อน trace ไม่หยุดเวลาของ node

โหมด Simulation ใช้ท่อในหน่วยความจำจำลองสายภายในเครื่อง และทำ handshake เข้ารหัสด้วยโปรโตคอลเดียวกับ daemon
รุ่นนี้ใช้ wire 4 จึงต่อกับ v0.0.3 ไม่ได้
ไม่มีเพดาน node ที่หน้าเว็บ แต่ไม่ได้รับประกันขนาดไม่จำกัด (scenario สำเร็จรูปจำกัด 5,000 node)
ผลเดิม 150 node วงเดียวและ 500 node หลายวงยังไม่ผ่าน ดูข้อจำกัดใน `docs/web-sandbox-plan.md`

### โหมด Real network ใน Lab

สร้าง `synapta-lab` และ `synapta-node` จากชุดเดียวกัน เปิด daemon ตามหัวข้อ [รัน TCP ข้ามเครื่อง](#รัน-tcp-ข้ามเครื่อง) ด้วย config ที่มี `[api]` แล้วเปิด Lab โดยชี้ไปยัง `data_dir` ของ daemon บนเครื่องเดียวกัน

```powershell
cargo build --release -p synapta-node -p synapta-lab --bins --locked --offline
.\target\release\synapta-lab.exe --network-node .\data-a
```

เปิดหน้า Lab เลือก **Real network** แล้ววางค่าใน `data-a/api-token` โหมดนี้แสดง peer ที่ค้นพบ
IP หลักและ IP สำรอง จำนวน hop และโหนดกลาง เลือก capability และ **Automatic** หรือระบุโหนดปลายทางได้
ใช้ **Explain route** เพื่อดูการตัดสินใจก่อนส่ง หรือ **Invoke** เพื่อเรียกงานผ่าน TCP จริง

เลือก **Simulation** เพื่อกลับไปยังผังจำลอง โหมด Real network อ่านข้อมูลจาก daemon ที่ชี้ไว้
ถ้า restart daemon ให้เชื่อมใหม่ด้วย token จากไฟล์ล่าสุด

## เริ่มเร็ว

ต้องมี Rust stable (ทดสอบกับ 1.99.1)

```
cargo test --workspace                              # เทสต์ทั้งหมด (unit + integration + E2E 3 process)
cargo run -p synapta-node --bin synapta-sandbox     # สาธิตครบ flow: เปิด node A/B/C แยก process แล้วรันทุกขั้น
```

`synapta-sandbox` เปิด node ทั้งสามเป็น process แยกบน `127.0.0.1:47321-47323` (API `48321-48323`)
ไล่ทดสอบ TEST-01…10 พิมพ์ request/response และ routing decision จริง แล้วสรุป PASS/FAIL
ทุกอย่าง (key, config, log แยกต่อ node, `transcript.json`) อยู่ในโฟลเดอร์ชั่วคราวที่บอกตอนจบ
ถ้า port ชนให้ใช้ `--auto-ports`

### รัน node เอง

```
synapta-node keygen --out examples/sandbox/keys/node-a.key      # ทำทั้ง a, b, c
synapta-node run --config examples/sandbox/node-c.toml          # แล้ว b, แล้ว a (คนละ terminal)
synapta --node examples/sandbox/data/node-a status
synapta --node examples/sandbox/data/node-a invoke math.add '{"a":2,"b":3}'
synapta --node examples/sandbox/data/node-a invoke test.execute '{"suite":"smoke"}' --target node-c
synapta --node examples/sandbox/data/node-a explain test.execute
```

คำสั่ง CLI ทั้งหมด: `synapta` (ไม่ใส่อะไร) จะแสดงวิธีใช้

### รัน TCP ข้ามเครื่อง

ดู IP ของอะแดปเตอร์ที่ใช้งานด้วย `ipconfig` บน Windows เลือก IP และวงที่เครื่องปลายทางเข้าถึงได้
ตั้งค่าบนโหนดที่จะเข้าร่วม แล้วให้แต่ละโหนดสร้าง key ของตัวเองและแลกเฉพาะไฟล์ `.pub` สำหรับ `[[trust]]`

```powershell
cargo build --release -p synapta-node --bins --locked --offline
.\target\release\synapta-node.exe keygen --out .\pilot-a.key
.\target\release\synapta-node.exe run --config .\pilot-a.toml
```

ตัวอย่าง `pilot-a.toml` สำหรับโหนดที่อยู่ทั้ง Ethernet และ Radmin ให้แทน IP และ public key ด้วยค่าจริงของแต่ละเครื่อง

```toml
[node]
id = "pilot-a"
name = "Pilot A"
type = "server"
listen = "192.168.10.20:47322"
data_dir = "data-a"

[identity]
private_key_file = "pilot-a.key"

[api]
listen = "127.0.0.1:0"

[network]
allow = ["192.168.10.0/24", "26.12.34.7/32", "26.12.34.8/32"]
listen = ["26.12.34.7:47322"]

[discovery]
seeds = ["26.12.34.8:47322"]

[[trust]]
node_id = "pilot-b"
public_key_file = "pilot-b.pub"

[[capabilities]]
name = "math.add"
```

`network.allow` เป็น CIDR ของ IP ที่รับและเชื่อม TCP ได้ ใช้ `/32` หรือ `/128` เพื่อจำกัดรายเครื่อง
ใส่ IP ของอะแดปเตอร์ที่ต้องการเปิดพอร์ตใน `node.listen` และ `network.listen` รวมได้สูงสุด 16 IP/port
LAN, Radmin, Tailscale และ VPN อื่นใช้ TCP และ routing ของระบบปฏิบัติการ พอร์ต TCP ของโหนดต้องผ่าน firewall ของวงที่เลือก
สำหรับ IPv6 ใช้รูปแบบ `[ip]:port` กับ IPv6 unicast ที่ใช้ได้จากเครื่องอื่น
ถ้าไม่มี `[network]` ค่าเริ่มต้นคือ loopback และ HTTP API ฟังที่ loopback ทุกโหมด

โหนดเริ่มค้นพบกันผ่าน `discovery.seeds` หรือ peer ที่เชื่อมเข้ามา แล้วเรียนรู้โหนดที่เชื่อถือได้จาก advert ที่เซ็นแล้ว
ถ้าปลายทางอยู่นอกวงที่เชื่อมตรงได้ ข้อมูล advert ยังใช้เลือกเส้นทางผ่านโหนดกลางได้
ใช้ `synapta --node data-a status` ดู peer และ IP ที่ประกาศ และ `synapta --node data-a explain math.add --target pilot-b` ดูจำนวน hop
การตั้งค่า IP ของ listener อ่านตอนเริ่มโหนด ผลทดสอบจริงอยู่ใน [รายงานทดสอบ](docs/test-report.md#tcp-ข้ามเครื่อง-msi--app01-2026-11-29)

### สิทธิ์ของแต่ละเครื่อง (ใช้แบบเดียวกันทั้ง node ที่รันเองและ SynaptaOS)

| ชั้น | ใน `node.toml` | ถ้าไม่ได้สิทธิ์ |
|---|---|---|
| ต่อเข้ามาได้ไหม | `[[trust]]` (หรือบัตรจาก `[[trust_authority]]`) | ถูกปฏิเสธตั้งแต่ handshake (`untrusted_peer`) |
| เรียกอะไรได้บ้าง | `allow` ใน `[[capabilities]]`: node id ที่เรียกได้, `"*"` = ทุกเครื่องที่ trust | ฝั่งผู้เรียกเห็นตั้งแต่เลือกเส้นทางว่า `not allowed` เครื่องตัวเองเรียกได้เสมอ |

node ที่รันเองแก้สองส่วนนี้ในไฟล์ SynaptaOS เขียนไฟล์นี้ให้จากหน้า "งาน" (`[network.machines."<node id>"]` ใน config ของ OS):
บล็อก = ไม่ใส่ใน `[[trust]]` · "เห็นกันแต่ส่งงานไม่ได้" = อยู่ใน `[[trust]]` แต่ไม่อยู่ใน `allow` ของ `agent.syn`

ต่อ node ที่รันเองเข้ากับเครื่องที่มี SynaptaOS: ฝั่ง node ใส่ `[[trust]]` ด้วย `node_id` และ `public_key` ที่ `synapta-os info --json`
บนเครื่องนั้นพิมพ์ให้ และ seed ไปที่ `<IP ของเครื่องนั้น>:7611` · ฝั่ง SynaptaOS ใส่ `[[network.peers]]` (`address`, `node`, `public_key`)
ใน config ของ OS แล้วตั้งสิทธิ์ของมันในหน้า "งาน" ได้เหมือนเครื่องอื่น

### เทสต์กับ UTCP SDK ทางการ (Python)

```
python -m venv .venv-utcp && .venv-utcp/Scripts/pip install -r scripts/utcp-official/requirements.txt
SYNAPTA_UTCP_PYTHON=.venv-utcp/Scripts/python cargo test -p synapta-gateway --test utcp -- --include-ignored
```

ถ้าไม่ตั้ง `SYNAPTA_UTCP_PYTHON` เทสต์นี้จะขึ้นเป็น `ignored` (ไม่นับว่าผ่าน)

## โครงสร้าง

```
crates/
  synapta-core/      ตัว protocol: transport, handshake, discovery, registry, routing, execution
  synapta-gateway/   HTTP API ภายในเครื่องของ node: UTCP adapter + endpoint ควบคุม + client
  synapta-lab/       เว็บจำลองวงเครือข่าย trace/replay และสถานการณ์ทดสอบ
  synapta-node/      โปรแกรม: synapta-node (daemon), synapta (CLI), synapta-sandbox (สาธิต/E2E)
examples/sandbox/    config ของ node A/B/C
scripts/utcp-official/  สคริปต์ทดสอบด้วย UTCP Python SDK ทางการ
docs/                เอกสาร (ดูด้านล่าง)
```

ถ้าส่วนไหนพัง เปิดตรงนี้ก่อน:

| อาการ | ไฟล์ |
|---|---|
| node หากันไม่เจอ / handshake ไม่ผ่าน | `synapta-core/src/discovery/{link,handshake}.rs` |
| เลือกเครื่องผิด / งานไม่กระจาย | `synapta-core/src/routing/mod.rs` (policy) · `routing/ledger.rs` (งานที่ส่งแล้วแต่ advert ยังไม่เห็น) · `routing/dispatch.rs` (ส่งงาน) |
| งานค้าง / ยกเลิกไม่ได้ | `synapta-core/src/execution/jobs.rs` |
| config ไม่ผ่าน | `synapta-core/src/config.rs` |
| UTCP client เรียกไม่ได้ | `synapta-gateway/src/utcp.rs` · `routes.rs` |

## เอกสาร

- [`docs/architecture.md`](docs/architecture.md) — ส่วนประกอบและการตัดสินใจหลัก
- [`docs/protocol.md`](docs/protocol.md) — สเปกข้อความบนสาย
- [`docs/routing.md`](docs/routing.md) — กฎการเลือก node
- [`docs/utcp-integration.md`](docs/utcp-integration.md) — UTCP adapter และผลทดสอบกับ SDK ทางการ
- [`docs/spec-review.md`](docs/spec-review.md) — ช่องโหว่ที่พบใน spec ต้นทาง และวิธีปิด
- [`docs/test-report.md`](docs/test-report.md) — ผลทดสอบพร้อมหลักฐาน
- [`docs/agent-guide.md`](docs/agent-guide.md) — คู่มือให้ agent เปิด/ปิดและสั่ง Synapta Lab ผ่าน HTTP
- [`docs/lab-file-sync-design.md`](docs/lab-file-sync-design.md) — ออกแบบ: ผัง/trace/status ของ Lab เป็นไฟล์ JSON (ยังไม่ได้ทำ)
- [`docs/roadmap.md`](docs/roadmap.md) — ข้อจำกัดที่รู้แล้ว และแผนถัดไป

## ความปลอดภัย

- ค่าเริ่มต้นของ peer TCP คือ loopback โหมดเครือข่ายต้องระบุ IP และ CIDR ชัดเจน
- ทุกการเชื่อมต่อต้องผ่าน handshake แบบลายเซ็น Ed25519 สองทาง ด้วย key ใน trust list หรือบัตรที่ authority ที่เชื่อถือได้ออกให้
- ทุก frame หลัง handshake เข้ารหัสและกันแก้ไข/ส่งซ้ำ (Noise NN, ChaCha20-Poly1305) key ใหม่ทุก connection
- ต่อรอง wire version ใน handshake และผูกไว้ในลายเซ็น — คนกลางหลอกให้ถอยไป version เก่าไม่ได้
- ก่อนยืนยันตัวตน รับข้อความได้ไม่เกิน 4 KiB
- เครื่องปลายทางเป็นคนตัดสินสิทธิ์ (`allow` ต่อ capability) — ไม่เชื่อการตรวจของฝั่งผู้เรียก
- ไม่มีโค้ดส่วนไหนใน core ที่รันคำสั่งบนเครื่องได้ (มีเทสต์กันไว้) executor ทั้งหมดเป็น mock ที่ไม่แตะ host
- private key และ API token เขียนแบบเจ้าของอ่านได้คนเดียว (Unix 0600)

## License

Copyright (c) 2026 Ninlapat5G. All Rights Reserved. เปิดให้ดูโค้ดเท่านั้น ไม่ใช่ open source ห้ามนำไปใช้ ดัดแปลง หรือแจกจ่ายต่อโดยไม่ได้รับอนุญาตเป็นลายลักษณ์อักษร ดู [LICENSE](LICENSE)
