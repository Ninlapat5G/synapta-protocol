# ข้อจำกัดที่รู้แล้ว และ Roadmap

## Known limitations (v0.0.4)

### ความปลอดภัย
- **node id เห็นในที่แจ้งตอน handshake** — คนดักสายรู้ว่า node ไหนคุยกับ node ไหน (ไม่รู้ว่าคุยอะไร)
  ถ้าต้องซ่อน: ย้าย id เข้าไปในส่วนที่เข้ารหัส (แลกกับการรู้ช้าลงว่าอีกฝั่งไม่อยู่ใน trust list)
- **ต่อกับ node v0.0.1 / v0.0.2 / v0.0.3 ไม่ได้** — ต้องอัปเดตทุก node เป็น v0.0.4 พร้อมกันครั้งนี้ (ได้ `version_mismatch` ชัดเจน ไม่ค้าง)
  ตั้งแต่ v0.0.4 ไป release ที่ไม่เปลี่ยน wire version คุยกับรุ่นก่อนได้ (ดู "Version และความเข้ากันได้" ใน `protocol.md`)
- **ยังไม่มี build ไหนพูดได้หลาย wire version** — การต่อรองและการกันหลอกให้ถอย version มีแล้ว แต่ช่วงยังมีค่าเดียว
  วันที่ต้องเปลี่ยน wire แบบเข้ากันไม่ได้ ต้องเลือกว่าจะเก็บโค้ดของ version เก่าไว้กี่รุ่น
- **heartbeat timeout ต่ำเกินบนเครื่อง CPU แน่น** ทำ link หลุดและงานที่ค้างบน link ได้ `ConnectionLost` — ค่าเริ่ม 3 s พอสำหรับเครื่องทั่วไป
  (เทสต์ใช้ 600 ms เพื่อจับ peer ตายเร็ว และพบว่าหลุดเมื่อรันโหลดหนักซ้อนกัน 3 ชุด)
- **ไม่มีการเพิกถอน key** — เอา peer ออกจาก trust list ต้อง restart node
- **peer ที่เชื่อใจแล้วยังทำ DoS ได้** — เช่น ส่ง advert ถี่ ๆ ให้ตรวจลายเซ็น (มีเพดาน connection/request แต่ไม่มี rate limit)
- **API token** สร้างใหม่ทุกครั้งที่ node เริ่ม ผู้ใช้ UTCP ต้องอ่านไฟล์ใหม่หลัง restart · บน Windows สิทธิ์ไฟล์อาศัย ACL ของโฟลเดอร์
- **ทุกคนที่ถือ token ทำได้เท่ากับตัว node** — ยังไม่มีสิทธิ์แยกต่อผู้ใช้/agent
- ช่อง handshake ขาเข้ามีจำกัด (64) โปรแกรมในเครื่องที่เปิด connection ค้างไว้กินช่องได้ครั้งละ `handshake_ms`

### Discovery / state
- `adverts.sync` ส่งรายการเวอร์ชันและ advert ที่ขาดแล้ว แต่ยังไม่มี pagination — cluster ใหญ่มากยังชน frame 1 MiB ได้
- full mesh ภายในวงยังใช้ N×(N−1) connection มี relay ข้ามวงแล้ว แต่ผัง 150 node วงเดียวและ 500 node หลายวงยังไม่ผ่านผลวัดเดิม
- ข้อมูลทรัพยากรช้ากว่าความจริงได้ถึง `advert_min_interval_ms` + เวลาเดินทาง — ledger ของผู้เรียกแก้ให้เฉพาะงานของตัวเอง
  งานจากผู้เรียกคนอื่นยังเห็นช้า (เครื่องปลายทางตรวจซ้ำและตอบ `busy` แล้ว routing ไปเครื่องถัดไป)
  ภายใต้โหลดหนัก `busy` เด้งยังเกิดราว 1.5 ครั้งต่องาน (ดู `test-report.md`) — ปลอดภัย แต่เสียไป-กลับหนึ่งรอบ
  ถ้าต้องลด: ให้ `busy` แนบจำนวนงานจริงกลับมา แล้ว ledger จดว่าเครื่องนั้นเต็มจนกว่า advert ใหม่มา
- peer ที่รู้จาก advert และ dialer ยอมแพ้แล้ว จะถูก dial ใหม่ทันทีเมื่อ restart/เปลี่ยนที่อยู่/ต่อเข้ามาเอง หรือรอ retry ที่ถอยนานขึ้น; advert refresh ธรรมดาไม่เริ่มใหม่ทุกครั้ง
  seed ใน config ไม่มีปัญหานี้ (ลองใหม่ทุก `seed_retry_ms` ตลอด) แต่ seed ที่ปฏิเสธเราถาวร (เช่นไม่อยู่ใน trust list) จะขึ้น log เตือนทุกรอบ

### Execution
- executor ในตัวเป็น mock ทั้งหมด งานจริงใช้ `forward` ส่งต่อให้โปรแกรมบนเครื่องเดียวกันทาง HTTP loopback (`execution/forward.rs`)
  ผลลัพธ์ส่งกลับเมื่องานจบเท่านั้น ยังไม่มี progress ระหว่างทาง
- cpu/memory อ่านจากเครื่องจริงเมื่อ `[resources] source = "host"` (ทุก 5 วินาที) ค่าเริ่มต้นยังเป็นค่าจาก config (`mocked: true`) สำหรับเทสต์และ Lab · availability ยังมาจาก config
- delivery แบบ at-most-once — ไม่มี retry อัตโนมัติหลัง timeout (ตั้งใจ ดู `docs/routing.md`)
- job event เป็น best effort (คิวเต็มทิ้งได้) สถานะสุดท้ายถามได้เสมอภายใน `job_retention_ms`
- job ไม่ถูกเก็บลงดิสก์ — node restart แล้ว job หาย
- ถ้า connection ของผู้ส่งหลุด job ยังทำต่อจนจบ แต่ event ระหว่างนั้นหาย (ถาม status ได้หลังต่อใหม่)

### UTCP
- ทดสอบกับ Python SDK ทางการตัวเดียว (utcp 1.2.0 / utcp-http 1.1.15) · ใช้เฉพาะ protocol `http` ไม่มี streaming
- เทสต์ SDK ทางการไม่อยู่ใน `cargo test --workspace` อัตโนมัติ (ต้องมี Python)

## สถานะเฟส

daemon เริ่มทดสอบ TCP ข้ามเครื่องได้ด้วย CIDR และ IP ของอะแดปเตอร์ที่กำหนดใน `[network]`
เว็บ Synapta Lab เปิดผ่าน loopback หรือ Tailscale ของเครื่องที่รันได้ และใช้ SimNetwork สำหรับโหนดจำลอง

## Roadmap (เรียงตามสิ่งที่กันพังได้มากสุด)

1. ~~**Secure channel**~~ — **เสร็จใน v0.0.2:** Noise NN + ลายเซ็น Ed25519 บน handshake hash (`docs/protocol.md`)
2. **TCP ข้ามเครื่อง** — โหนดฟังหลาย IP และค้นพบ peer จาก seed กับ signed advert ได้แล้ว
   ทดสอบ relay ข้ามเครื่องผ่าน Radmin แล้วรอบแรก ส่วนการดึงรายชื่อเครื่องจาก Connect และการทดสอบข้ามเครื่องบน LAN/Tailscale ยังอยู่ในเฟส pilot
3. ~~**ทรัพยากรจริง**~~ — **เสร็จใน v0.0.6:** `[resources] source = "host"` (โหมดค่าจาก config ยังคงไว้สำหรับเทสต์)
4. **`script.execute`** — executor ที่รัน Syn-Script ใน sandbox ของตัวเอง พร้อมสิทธิ์ต่อ module ตาม `docs/language.md` §10 ของ Syn-Script
5. **ขยายขนาด** — delta sync มีแล้ว; เพิ่ม pagination, ลด full mesh และ rate limit ต่อ peer
6. **สิทธิ์ละเอียด** — scope ต่อ token / ต่อ agent, เพิกถอน key โดยไม่ต้อง restart
7. **UTCP streaming** (`streamable_http`) สำหรับ progress ของ async job · ทดสอบกับ TypeScript SDK
8. **Idempotency key** — ให้ผู้เรียกระบุ key แล้ว retry ได้อย่างปลอดภัย (เปลี่ยน at-most-once เป็น exactly-once สำหรับงานที่ต้องการ)
9. **ขอเข้าร่วมเครือข่าย** — เครื่องใหม่ขอเข้า เครื่องที่อยู่ในเครือข่ายแล้วกดรับ แล้วแลก id/key ให้กันเอง แทนการคัดลอกใส่ `[[trust]]` ด้วยมือ
   ตอนนี้ SynaptaOS ใช้ tailnet ของเจ้าของแทน (ทุกเครื่องใน tailnet ที่มี OS ต่อกันได้เอง) ส่วนเครื่องนอก tailnet ยังต้องคัดลอก

### ข้อจำกัด Lab / relay เพิ่มเติม
- ยังไม่เพิกถอนบัตรสมาชิกก่อนหมดอายุ และนาฬิกาคลาดกันมีผลต่อ card/envelope
- job progress events ไม่ข้าม relay แต่ status/result/cancel ใช้ได้
- ผู้ใช้ใน tailnet ที่เข้าถึง Lab ควบคุมผัง Simulation ได้ โหมด Real network ใช้ token ของ daemon
- ผังบันทึกอัตโนมัติ; trace ในหน้าเว็บไม่คงอยู่หลังปิด ส่วน trace ในไฟล์มีขอบเขตและอาจข้ามรายการเมื่อโหลดสูง
- ไม่มีเพดาน node ที่ UI ไม่ได้แปลว่ารองรับขนาดไม่จำกัด; scenario สำเร็จรูปจำกัด 5,000 node
