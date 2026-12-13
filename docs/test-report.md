# Test Report — Synapta Protocol v0.0.3

วันที่รัน: 2026-11-14 (ปรับ routing + เทสต์โหลด, secure channel v0.0.2 และบั๊ก + version v0.0.3: 2026-11-15) · Windows 11 · rustc/cargo 1.99.1 · ทุกการทดสอบอยู่บน 127.0.0.1 และโฟลเดอร์ชั่วคราวเท่านั้น

## คำสั่ง

```
cargo test --workspace                      # ทั้งหมด ยกเว้น UTCP SDK ทางการ
SYNAPTA_UTCP_PYTHON=<python ที่ลง utcp> cargo test -p synapta-gateway --test utcp -- --include-ignored
cargo run -p synapta-node --bin synapta-sandbox   # สาธิต 3 process
cargo clippy --workspace --all-targets -- -D warnings ; cargo fmt --all --check
```

## สรุป

| ชุด | จำนวน | ผล |
|---|---|---|
| unit (`synapta-core`) | 77 | ผ่านทั้งหมด |
| acceptance in-process (`synapta-core/tests/acceptance.rs`) | 12 | ผ่านทั้งหมด |
| ความเข้ากันได้กับ node รุ่นใหม่กว่า (`synapta-core/tests/compatibility.rs`) | 2 | ผ่านทั้งหมด |
| link ที่ต้องอยู่รอด / กลับมาเอง (`synapta-core/tests/link_resilience.rs`) | 2 | ผ่านทั้งหมด |
| การกระจายงานภายใต้โหลด (`synapta-core/tests/load_balancing.rs`) | 4 | ผ่านทั้งหมด |
| secure channel บนสายจริง (`synapta-core/tests/secure_channel.rs`) | 2 | ผ่านทั้งหมด |
| unit (`synapta-gateway`) | 3 | ผ่านทั้งหมด |
| UTCP + local API (`synapta-gateway/tests/utcp.rs`) | 3 + 1 | 3 ผ่าน · SDK ทางการ: `ignored` ใน `--workspace`, **ผ่าน** เมื่อรันด้วย `SYNAPTA_UTCP_PYTHON` |
| E2E 3 process (`synapta-node/tests/e2e.rs`) | 1 | ผ่าน |
| **รวม `cargo test --workspace`** | **106 ผ่าน, 0 ตก, 1 ignored** | |
| รวมเมื่อเปิด SDK ทางการ | 107 ผ่าน, 0 ตก | |

ความเสถียร: `acceptance` รันติดกัน 15 รอบ และทั้ง workspace (รวม E2E) 5 รอบ — ผ่านทุกรอบ ไม่มี flaky
หลังปรับ routing (v2): ทั้ง workspace 4 รอบติด · E2E 8 รอบติด · `load_balancing` 12 รอบติด — ผ่านทุกรอบ
หลังเพิ่ม secure channel (v0.0.2): ทั้ง workspace 4 รอบติด (รวมเทสต์โหลด) · SDK ทางการผ่าน — ผ่านทุกรอบ
v0.0.3 (บั๊ก + version): ทั้ง workspace 4 รอบติด (106 ผ่านทุกรอบ) · SDK ทางการผ่าน · `synapta-sandbox` build release ผ่านทุกข้อ
lint: `clippy -D warnings` สะอาด · `cargo fmt --check` สะอาด

## ผล TEST-01 … TEST-10

แต่ละข้อทดสอบสองระดับ: **in-process** (node แยก instance ใน process เดียว, port จาก OS) และ **3 process** (`synapta-sandbox`)

| Test | in-process | 3 process | หลักฐานที่เทสต์ตรวจ |
|---|---|---|---|
| TEST-01 Peer Discovery | ✅ `test_01_peer_discovery_and_handshake` | ✅ | node-a seed แค่ node-b แต่ READY กับ node-c (เรียนรู้จาก advert) · capability ใน registry ถูก · request ก่อน handshake ได้ `not_ready` และ connection ถูกปิด · execution counter ว่าง |
| TEST-02 Capability Routing | ✅ `test_02_capability_based_routing` | ✅ | `math.add` → `executed_by: node-b`, `sum: 5` · decision: selected node-b, `nodes_without_capability: 2` · counter node-b = 1, node-a ไม่มี |
| TEST-03 Explicit Target | ✅ `test_03_explicit_target` | ✅ | `test.execute` target node-c → node-c รัน · node-b (มี capability เดียวกัน) counter ไม่ขยับ · `mode: explicit` |
| TEST-04 Resource-Aware | ✅ `test_04_resource_aware_routing` | ✅ | job ยาวจริง 2 งานเต็ม node-b (2/2) → auto ไป node-c · node-b `rejection: at_capacity (2/2)`, `load_permille: 1000` · ไม่มี LLM |
| TEST-05 UTCP Cross-Node | ✅ `test_05_utcp_contract` · ✅ `test_05_official_utcp_sdk` (SDK ทางการ) | ✅ | SDK ทางการ discover 4 tool · `synapta.math.add` → node-b `{sum:5}` · target node-c ผ่าน query · error 404 `capability_not_supported` · counter ยืนยัน node-a ไม่ได้รันแทน |
| TEST-06 Invalid Target | ✅ `test_06_invalid_explicit_target` | ✅ | node-x → `target_not_found` · node-c + math.add → `capability_not_supported` · `attempts` ว่าง · ไม่มี node ไหนรัน |
| TEST-07 Peer Failure | ✅ `test_07_peer_failure` · ✅ `test_07b_silent_peer_detected_by_heartbeat_timeout` | ✅ (kill process จริง) | node-b → `UNAVAILABLE` · auto `test.execute` → node-c · explicit node-b → `target_unavailable` · `math.add` → `no_eligible_node` · node-a ยังทำงาน · peer ที่ handshake แล้วเงียบ ถูกจับได้ด้วย heartbeat timeout (`last_error` มี "heartbeat") |
| TEST-08 Async Job | ✅ `test_08_async_job_lifecycle` | ✅ | ได้ job id · status `running` · progress event 4/4 (3 process: 5/5) + `job_finished` · ผล `succeeded` · cancel → `cancelled` และ active_jobs กลับเป็น 0 · หลัง retention status = `job_not_found`, `retained_jobs: 0` |
| TEST-09 Isolation & Security | ✅ `test_09_isolation_and_security` · ✅ `test_09_no_host_command_execution_in_core` · ✅ `local_api_rejects_…` | — | listener ทุกตัว loopback · `0.0.0.0` ถูกปฏิเสธตอน start · node นอก trust list handshake ไม่ผ่าน (`untrusted_peer`) · capability ที่ไม่อนุญาต: router ข้าม + ปลายทางปฏิเสธแม้ส่งตรงข้าม router · malformed JSON / length 4 GB / ขยะ HTTP → error + ปิด connection, node ยังตอบ · สแกน source core ไม่มี `std::process`/`tokio::process`/`Command::new` · local API: token ผิด 401, Host ปลอม 403, body ใหญ่ 413, JSON เสีย 400 |
| TEST-10 Deterministic | ✅ `test_10_deterministic_routing` + unit `decision_does_not_depend_on_peer_order` | ✅ | explain 50 ครั้ง ได้ JSON ตรงกันทุกไบต์ · invoke จริง 10 ครั้ง: explain ทายเครื่องที่รันถูกทุกครั้ง, สลับ B/C ตามลำดับ · เปิด cluster ใหม่แล้วได้ลำดับเดิมทุกตัว · สลับลำดับ peer แล้วผลเหมือนเดิม |

เพิ่มเติม: `restart_after_clock_regression_still_outranks_old_adverts` (incarnation เพิ่มเสมอหลัง restart แม้นาฬิกาถอยหลัง)
และ E2E ตรวจว่าแต่ละ node เขียน log แยกไฟล์เป็น JSON lines และไม่มีคำเตือน trust ปลอม

## ผลจาก `synapta-sandbox` (3 process, port ตาม spec)

```
started node-c: pid 19068 listen 127.0.0.1:47323 api Some(127.0.0.1:48323)
started node-b: pid 29820 listen 127.0.0.1:47322 api Some(127.0.0.1:48322)
started node-a: pid 13204 listen 127.0.0.1:47321 api Some(127.0.0.1:48321)
...
==== summary ====
PASS  TEST-01 discovery + handshake
PASS  TEST-02 capability-based routing
PASS  TEST-03 explicit target
PASS  TEST-04 resource-aware routing
PASS  TEST-05 UTCP cross-node invocation
PASS  TEST-06 invalid explicit target
PASS  TEST-08 async job lifecycle
PASS  TEST-10 deterministic routing
PASS  TEST-07 peer failure (node-b killed)
PASS  graceful shutdown
```

node-b ถูก kill แบบ hard kill — node-a เห็น `UNAVAILABLE` ทันที (TCP reset) · กรณีที่ไม่มี reset (peer ค้าง)
ใช้ heartbeat timeout ซึ่งทดสอบใน `test_07b` (ค่าในเทสต์ 600 ms, ค่าเริ่มต้น 3 s)

## ตัวอย่าง request/response จริง

```
node-a POST /tools/math.add {"a":2,"b":3}
-> 200 {"executed_by":"node-b","job_id":"91e7d5eefbd73da2","result":{"sum":5},
        "routing":{"mode":"automatic","selected":"node-b","policy":"least-loaded-v2",
                   "candidates":[{"node_id":"node-b","eligible":true,"load_permille":0,"cpu_percent":20,"rank":1}],
                   "nodes_without_capability":2,"attempts":[{"node_id":"node-b","outcome":"ok"}]}}

node-a POST /tools/test.execute?target=node-b   (หลัง kill node-b)
-> 503 {"error":{"code":"target_unavailable","message":"node-b is Unavailable"},
        "routing":{"mode":"explicit","candidates":[{"node_id":"node-b","eligible":false,
                   "rejection":{"code":"link_not_ready","state":"UNAVAILABLE"}}]}}
```

routing decision ของ TEST-04 อยู่ใน [`routing.md`](routing.md)

## การกระจายงานภายใต้โหลด (`load_balancing.rs`)

node-a เป็นผู้เรียก · node-b และ node-c รับ `test.execute` ได้ทั้งคู่ · วัด "ใครรันกี่งาน" จากคำตอบ
และวัดจำนวนงานที่ **กำลังรันจริง** จากตัว node เองทุก 2 ms (ไม่ใช่จาก advert) เพื่อดูเพดานและอัตราการใช้งาน
รันเทสต์เดียวกันกับโค้ดก่อนแก้ (v1) และหลังแก้ (v2) บนเครื่องเดียวกัน

| สถานการณ์ | v1 (ก่อน) | v2 (หลัง) |
|---|---|---|
| งานสั้น 100 งาน ส่งทีละงาน (B, C ว่างทุกครั้ง) | B 100 · C 0 | **B 50 · C 50** |
| ยิงพร้อมกันทีละ 4 งาน × 10 รอบ (ช่องว่างพอดี 4) | แบ่ง 2+2 ได้ แต่ `busy` เด้ง 20 ครั้ง | **2+2 ทุกรอบ, `busy` 0** |
| โหลดเกินต่อเนื่อง 4 วินาที: 6 ผู้เรียก, B=2 C=2, งาน 20–100 ms | ใช้งาน 70% / 70% · `busy` 465 | **ใช้งาน 82–91%** · `busy` 235–268 |
| เหมือนข้างบน แต่ B=4 C=2, 8 ผู้เรียก | ใช้งาน 75% / 74% · `busy` 584 | **ใช้งาน 82–89%** · `busy` 248–308 · B ได้ ~67% ตามสัดส่วน capacity |

ทุกสถานการณ์ทั้ง v1 และ v2: **ไม่มีเครื่องไหนรันเกิน `max_concurrent_jobs` แม้แต่ครั้งเดียว** (เพดานคุมโดยเครื่องปลายทาง)
และไม่มี error อื่นนอกจาก "คลัสเตอร์เต็ม" (`no_eligible_node` เมื่อทุกช่องมีงานจริง ผู้เรียกรอ 5 ms แล้วลองใหม่)

ตัวเลขโหลดต่อเนื่องเป็นค่าจาก 6 รอบ ช่วงที่แสดงคือต่ำสุด–สูงสุด · `busy` ที่ยังเหลือใน v2 มาจากงานของผู้เรียกที่จบแล้ว
และ advert ที่ออกก่อนงานถัดไปเริ่มแต่มาถึงทีหลัง (ledger ประมาณต่ำได้ทางเดียว — ดู `routing.md`)
แต่ละครั้งเสียแค่ไป-กลับหนึ่งรอบบน loopback และงานไม่ถูกรันซ้ำ

**ทดสอบเครื่องแน่น** (รัน 3 ชุดพร้อมกัน): การแบ่งงานยังถูก ไม่มีเครื่องเกินเพดาน อัตราใช้งานลดเหลือ 71–84% เพราะ CPU เครื่องเต็มเอง
ชุดเทสต์โหลดจึงตั้งเกณฑ์ไว้ที่ ≥ 75% (v1 ได้ 70–75% บนเครื่องว่าง)

## Secure channel (v0.0.2)

| สิ่งที่ต้องกัน | เทสต์ | ผล |
|---|---|---|
| อ่านข้อความบนสาย | `nothing_after_the_hello_is_readable_on_the_wire` — node จริงคุยผ่าน relay ที่บันทึกทุกไบต์ | เห็นแค่ `hello`/`hello_ack` กับ node id · ไม่เจอ input ของงาน, ชื่อ capability, `invoke`, `ping`, `advert`, ลายเซ็น |
| แก้ข้อความ | unit `any_flipped_byte_is_rejected` (พลิกทีละไบต์ทุกตำแหน่ง) · สายจริง `a_corrupted_frame_closes_the_link_and_runs_nothing` | ทุกไบต์ถูกปฏิเสธ · บนสายจริง: ได้ `connection_lost`, node-b ไม่ได้รันอะไร, ต่อใหม่แล้วใช้ได้ต่อ |
| ส่งซ้ำ / สลับลำดับ / record จาก session อื่น | unit `replayed_and_reordered_records_are_rejected`, `record_from_another_session_is_rejected` | ถูกปฏิเสธทั้งหมด |
| คนกลางที่ไม่มี key | unit `relaying_man_in_the_middle_is_refused` — คนกลางเปิด Noise แยกกับสองฝั่งและส่งลายเซ็นต่อ | dialer ปฏิเสธ (`failed to prove its identity`) · acceptor ไม่ยอมรับ session |
| frame ใหญ่เกิน | unit `size_limit_holds_on_both_sides`, `frames_round_trip_including_ones_spanning_many_records` (200 KB) | ฝั่งส่งและรับปฏิเสธ · frame หลาย record ถอดกลับถูก |
| node v0.0.1 / v0.0.2 | unit `hellos_from_older_releases_get_version_mismatch` | ได้ `version_mismatch` (ข้อความ "older than v0.0.3") |

เทสต์เดิมที่ยืนยันตัวตน (trust list, key ผิด, node ผิดที่ address) ยังผ่านบน handshake ใหม่ทั้งหมด

## บั๊กที่แก้ และความเข้ากันได้ (v0.0.3)

บั๊ก 1–3 ยืนยันด้วยเทสต์บนโค้ดเดิมก่อนแก้ทุกข้อ (ผลอยู่ในคอลัมน์ "ก่อนแก้")

| # | ปัญหา | ก่อนแก้ | เทสต์ | หลังแก้ |
|---|---|---|---|---|
| 1 | ping ใช้ช่อง request ร่วมกับงาน — ช่องเต็ม (32) ping ได้ `busy` แล้ว link ถูกตัด | 32 งานช้าพร้อมกัน: สำเร็จ 0, `connection_lost` 32 | `a_link_with_every_request_slot_busy_keeps_its_heartbeat` | สำเร็จครบ link ยัง READY |
| 2 | dialer ยอมแพ้หลังครบโควตา แม้เป็น seed — node ที่หายไปนานกลับมาแล้วไม่ถูกต่อ | B หาย 20 s แล้วกลับที่เดิม: A ไม่ต่อ และลืม B | `a_seed_that_was_away_for_a_long_time_is_found_again` | A ต่อกลับเอง (ยืนยันว่าเทสต์ล้มเมื่อปิดการลองใหม่ของ seed) |
| 3 | ผลของ invoke ค้างในตารางเดียวกับ job — invoke ถี่ ๆ ดันผล job ที่ยังไม่มีคนมารับออก | เพดาน 5 + invoke 10 ครั้ง: ผล job หาย (`job_not_found`) | unit `sync_calls_never_push_out_an_unfetched_async_result`, `a_timed_out_sync_call_leaves_nothing_behind` | ผล job อยู่ครบ invoke ไม่ทิ้งรายการ |
| 4 | ก่อนยืนยันตัวตนรับ frame ได้ถึง 1 MiB (อ่านจากโค้ด) | — | unit `oversized_hello_is_refused_before_it_is_read`, `the_session_gets_the_full_frame_limit` | handshake จำกัด 4 KiB · หลังยืนยันตัวตนได้เพดานเต็ม |

| ความเข้ากันได้ | เทสต์ | ผล |
|---|---|---|
| ต่อรอง version | unit `wire_ranges_meet_at_the_highest_shared_version` | เลือกตัวสูงสุดที่ร่วมกัน · ไม่มีร่วม → ไม่ต่อ |
| คนกลางแก้ช่วง version ใน hello | unit `an_edited_version_offer_is_refused` | ลายเซ็นไม่ผ่าน handshake ล้ม |
| acceptor เลือก version ผิด | unit `acceptor_choosing_another_version_is_refused` | dialer ปฏิเสธ |
| ข้อความชนิดใหม่จาก node รุ่นใหม่กว่า | unit `messages_from_a_newer_version_parse_as_unknown`, `unknown_fields_are_ignored` · สายจริง `messages_from_a_newer_release_do_not_close_the_link` | frame/notify ที่ไม่รู้จักถูกข้าม · request ที่ไม่รู้จักได้ `unsupported_request` ไม่ได้รันอะไร · link ใช้ต่อได้ |
| method ที่รู้จักแต่ params ผิด | unit `known_method_with_bad_params_is_still_an_error` | ยังเป็น error เหมือนเดิม |
| node ที่ไม่มี version ร่วม | สายจริง `a_node_on_another_wire_version_is_known_but_not_dialled` | เก็บ advert ไว้ใน registry แต่ไม่ dial |

## สิ่งที่พบและแก้ระหว่างทดสอบ

1. **คำเตือน trust ปลอม** — node ได้ advert ของตัวเองวนกลับมาแล้วตรวจลายเซ็นก่อนเช็กว่าเป็นของตัวเอง
   (node ไม่มี key ตัวเองใน trust list) → log `UntrustedPeer` ทุกครั้งที่ sync ไม่กระทบความถูกต้องแต่เป็น alarm ปลอม
   แก้: ทิ้ง advert ของตัวเองก่อนตรวจ · มี regression check ใน E2E
2. **log ระดับผิด** — peer ถูก kill แล้วขึ้น "bad frame" (WARN) ทั้งที่เป็น connection reset → แยกเป็น "connection lost" (INFO)
3. **incarnation จากนาฬิกา** (พบตอน review) — นาฬิกาถอยหลังระหว่าง restart ทำให้ advert ใหม่แพ้ของเก่า → เก็บค่าใน `data_dir`
4. **สิทธิ์ไฟล์** (พบตอน review) — private key / API token บน Unix เขียนแบบใครก็อ่านได้ → 0600
5. **เครื่องว่างเท่ากัน B ได้ทุกงาน / ยิงพร้อมกันกองที่ B** (v1) → policy v2: ledger + สลับเครื่องเมื่อโหลดเท่ากัน (ตัวเลขด้านบน)
6. **heartbeat 600 ms ทำ link หลุดตอนเครื่องแน่น** — ค่า 600 ms เป็นค่าของเทสต์ (จับ peer ตายให้เร็ว) พอรันโหลดหนัก 3 ชุดพร้อมกัน
   node ตอบ ping ไม่ทัน link ถูกปิด งานที่ค้างบน link นั้นได้ `ConnectionLost` (ถูกต้องตาม at-most-once ไม่ได้รันซ้ำ)
   เทสต์โหลดเปลี่ยนไปใช้ค่าเดียวกับ production (3 s) แล้วไม่หลุดอีก · **ข้อควรรู้:** เครื่องที่ CPU แน่นมากควรตั้ง `heartbeat_timeout_ms` เผื่อไว้
   v0.0.3 ตรวจซ้ำหลังแก้บั๊ก 1: เทสต์โหลดด้วย 600 ms รันเดี่ยวผ่าน แต่รัน 3 ชุดพร้อมกันยังหลุด → สาเหตุคือ CPU เต็มจริง ไม่ใช่บั๊ก 1
7. **บั๊ก 4 ข้อของ v0.0.3** — ดูตารางด้านบน
8. **`#[serde(other)]` ใช้กับ enum แบบ `{method, params}` ไม่ได้** (พบจากเทสต์ระหว่างทำ v0.0.3) — method ที่ไม่รู้จักแต่มี params
   ถูกอ่านเป็น error แทน `Unknown` · แก้: `Request` / `Notification` ตรวจชื่อ method กับรายการที่รู้จักก่อน (มีเทสต์ว่ารายการครบ)

## สิ่งที่ยังไม่ได้ทดสอบ

- เครือข่ายจริงหรือ Tailscale (ห้ามตาม scope)
- Linux/macOS — รันเฉพาะ Windows 11 (โค้ดไม่มีส่วนเฉพาะ OS ยกเว้นสิทธิ์ไฟล์ Unix ที่ยังไม่ได้รันจริง)
- UTCP SDK ภาษาอื่นนอกจาก Python
- ผัง 150/500 node ยังไม่ผ่านผลวัดเดิม ดู web-sandbox-plan.md

## ตรวจสอบ file sync ระหว่างพัฒนา (2026-11-16)

- ทดสอบซิงก์ผังสองทาง, เก็บไฟล์เสียตอนเริ่ม, node ซ้ำและเกิน 5,000, แก้ rings โดยไม่เริ่ม node ใหม่, เริ่มใหม่เมื่อแก้ค่าอื่น, trace/status และหมุนไฟล์ trace ในเทสต์ขนาดเล็ก
- release build เปิดผัง 30 node วงเดียวพร้อม journal: พบครบ 870 directed links และหน่วยความจำสูงสุดที่ตรวจพบ 301 MiB ในรอบทดสอบ
- ผัง 100 node / 10 วง พร้อม journal: ครบ 1,080 directed links ติดต่อกัน 5 ตัวอย่าง หน่วยความจำสูงสุดที่ตรวจพบ 779 MiB และไม่พบ `heartbeat failed` ใน trace ของรอบนี้ หลังปรับเวลาเผื่อ heartbeat ใน Lab จาก 3 เป็น 10 วินาที (node ที่ crash จึงอาจถูกตรวจพบช้าลง)
- **ข้อจำกัดวงเดียว 100 node:** หลังปรับเวลาเผื่อ การทดลองถูกหยุดเมื่อหน่วยความจำเกิน 2 GiB ขณะมี 6,217 จาก 9,900 directed links รุ่น v0.0.4 ภายใต้โหลดเดียวกันก็ชนเพดานนี้ จึงไม่อ้างว่าผ่านกรณีวงเดียว 100 node

## ตรวจรับ v0.0.4 (2026-11-16)

- cargo test --workspace --locked: 135 ผ่าน, 0 ล้ม, 1 ignored (UTCP Python SDK ต้องติดตั้งแยก)
- fmt/clippy/build ผ่าน; synapta-sandbox --auto-ports ผ่าน discovery/routing/UTCP/job/failure/shutdown
- Chrome headless: สร้าง 3 วง 12 node ผ่านหน้าเว็บ เลือก r1-n1 → r3-n4 ส่ง math.add 2+3 ได้ 5 ผ่าน 3 hop
- เปิด replay ได้ ไม่มี JavaScript error; ตรวจภาพ desktop 1365×900 และมือถือ 390×844 แล้ว
- 30 node วงเดียว: เชื่อมครบ 870 directed links ใน 4,072 ms รวมสร้าง node (สร้าง 3,773 ms)
- burst 100 math.add: 43 ms, error 0; 99 งานรัน local ตามกฎ hop น้อยเมื่อโหลดเท่ากัน อีก 1 งานรัน remote
- ตัวเลขนี้วัดขณะเครื่องทำงานอื่นด้วย ไม่ใช่การเปรียบเทียบ performance แบบควบคุมโหลด
- ผลเดิม 150 node วงเดียวและ 500 node หลายวงยังไม่ผ่าน ไม่รับรองผังขนาดนี้ในรุ่นทดลอง

## Synapta Lab บน app01 — ผลล่าสุดและงานทดสอบค้าง (2026-11-28)

- **ขอบเขตที่เจ้าของกำหนด** ใช้ Lab สำหรับออกแบบผัง และรักษาพฤติกรรมเครือข่ายจริงระหว่างการทดลอง รวมถึง handshake, heartbeat, timeout และการหลุดของสาย การแก้ล่าสุดให้ตัวจำลองใน `synapta-core` ตรวจวงร่วมของ peer ก่อนเปิดลิงก์ตรง ข้อมูลปลายทางข้ามวงยังอยู่ใน advert เพื่อใช้ relay ส่วน TCP จริงใช้ค่าเริ่มต้นเดิม
- **500 node แบบต้นไม้ 50 วง × 10** หลังแก้ ลิงก์สูงสุดเพิ่มจาก 2,060 เป็น 4,600 จากเป้า 5,480 และการต่อสายตรงข้ามวงที่ล้มเหลวลดจาก 181,081 ครั้งเป็นศูนย์ ลิงก์เหลือ 3,064 ในตัวอย่างสุดท้าย และ advert ถูกทิ้งเพราะคิวเต็ม 108,885 ครั้ง เทียบกับ 16,226 ครั้งก่อนแก้
- **500 node แบบสาย 5 วง × 100** ลิงก์สูงสุดเพิ่มจาก 11,361 เป็น 17,700 จากเป้า 50,300 และรอบหลังหยุดที่เพดานหน่วยความจำโปรเซส 14 GiB ส่วนผังควบคุม 500 node แบบแยกวงยังต่อครบ 4,500 ลิงก์ และผังเล็ก 12 node ส่ง `math.add` ข้าม 3 hop ได้ 42
- **ทดสอบต่อเมื่อเจ้าของสั่ง** ใช้ผังต้นไม้ 50 วง × 10 เดิมและ build ล่าสุดบน `app01` ทยอยเปิด node เป็นชุด รอให้ลิงก์และเส้นทางนิ่งแล้วเปิดชุดถัดไป จับเวลาเปิดทั้งหมดและเวลานิ่งหลังชุดสุดท้าย พร้อมวัดลิงก์สูงสุดและลิงก์สุดท้าย, handshake/heartbeat timeout, advert คิวเต็ม, `adverts.sync` ล้มเหลว, CPU และหน่วยความจำ เปรียบเทียบกับรอบเปิดทั้งหมดรวดเดียวโดยใช้ค่าเครือข่ายเดิม
- **เกณฑ์ก่อนขยาย** รันครบ 500 node เห็น 5,480 directed links ในห้าตัวอย่างติดกันห่างประมาณ 5 วินาที และส่งงานข้ามวงได้ผลถูกต้อง ถ้ายังไม่ผ่าน ให้ประเมินการจำกัด `adverts.sync` พร้อมกันต่อ node และจัดลำดับ heartbeat ผ่านลิงก์เดิม แล้ววัดซ้ำ กรณี 1,000 node เชื่อมข้ามวงยังรอผลที่ 500 node
- ผลเทียบก่อนและหลังอยู่ที่ `target/lab-app01-500-results.json`, `target/lab-app01-adjacency-results.json` และ `target/lab-app01-adjacency-samples.jsonl` บน `app01` มี log อยู่ใน `C:\Nin\synapta-lab-scale-20261128\run-02` และ `C:\Nin\synapta-lab-adjacency-20261128\comparison`

### ทดสอบทยอยเปิดโหนดบน app01

ใช้ `synapta-lab` 0.0.5 ไฟล์เดียวกับรอบเปิดพร้อมกัน ผังต้นไม้ 50 วง × 10 แบบเดิม รอบละ state directory แยกกัน ตรวจสถานะทุกประมาณ 5 วินาที โดยชุดระหว่างทางต้องมีลิงก์ครบสามตัวอย่างและมีเส้นทางจาก `r1-n1` ถึงโหนดปลายวงสุดท้ายของชุดนั้น ชุด 500 ใช้เกณฑ์ห้าตัวอย่างและต้องเรียก `math.add` ข้ามวงได้ 42 กำหนดเวลาชุดละ 90 วินาที

| วิธีเปิด | โหนดที่ยืนยันว่าพร้อม | หลักฐานเมื่อเพิ่มต่อ | ผล 500 โหนด |
| --- | --- | --- | --- |
| เปิดพร้อมกัน | เปิดครบ 500 ใน 77.7 วินาที | 4,600 ลิงก์สูงสุดและเหลือ 3,064 จากเป้า 5,480 ในตัวอย่าง API สุดท้าย | ไม่ผ่านภายใน 180.7 วินาที |
| ทยอยเปิดทีละ 50 | 250 โหนดและ 2,730 ลิงก์ที่ 99.5 วินาที มีเส้นทางไป `r25-n1` 4 hops | API สร้างโหนดชุด 300 สำเร็จ การอ่านสถานะหมดเวลา 3 ครั้ง ไฟล์ `lab-status.json` ตอนท้ายเห็น 300 โหนดและ 3,280 ลิงก์ครบหนึ่งครั้ง | หยุดที่ชุด 300 หลัง 202.8 วินาที ยังยืนยันความเสถียรและการส่งงานไม่ได้ |
| เริ่มทีละ 50 แล้วลดเหลือ 10 หลังครบ 250 | 290 โหนดและ 3,170 ลิงก์ที่ 198.5 วินาที มีเส้นทางไป `r29-n1` 4 hops | API สร้างโหนดชุด 300 สำเร็จ การอ่านสถานะหมดเวลา 4 ครั้ง ไฟล์ `lab-status.json` ตอนท้ายเห็น 300 โหนดและ 3,280 ลิงก์ครบหนึ่งครั้ง | หยุดที่ชุด 300 หลัง 297.1 วินาที ยังยืนยันความเสถียรและการส่งงานไม่ได้ |

ระหว่างยืนยันชุด 250 ในรอบทีละ 50 โปรเซสใช้ CPU เฉลี่ยประมาณ 3.8 จาก 4 คอร์ในช่วงที่ลิงก์ครบสามตัวอย่าง รอบชุดละ 10 ใช้เฉลี่ยประมาณ 3.7 จาก 4 คอร์จากจุดยืนยัน 290 จนหยุด ทั้งสองรอบใช้หน่วยความจำส่วนตัวสูงสุด 3,439 และ 3,421 MiB ตามลำดับ และเหลือ RAM เครื่องประมาณ 24.6 GiB ตอนหยุด พบ `outbound queue full` 446 และ 137 ครั้งตามลำดับ ส่วน handshake timeout, heartbeat timeout และ `adverts.sync` ล้มเหลวเป็นศูนย์ใน log ทั้งสองรอบ ตัวเลขสะสมเทียบกับรอบ 500 พร้อมกันโดยตรงไม่ได้เพราะโหลดและเวลาต่างกัน

ตรวจ snapshot สุดท้ายของทั้งสองรอบเทียบรายคู่กับวงที่แต่ละโหนดสังกัดแล้ว ทั้ง 3,280 ลิงก์ตรงกับผัง การทดสอบยืนยันได้ว่าแบ่งชุดเล็กช่วยเพิ่มจุดที่วัดผลได้จาก 250 เป็น 290 โหนด แต่อาการอ่านสถานะหมดเวลาที่ 300 ยังเกิดซ้ำแม้เปิดเพิ่มเพียง 10 โหนด การทดสอบนี้ยังแยกเวลา CPU ของ protocol, trace journal และ API ไม่ได้ และยังไม่เริ่มชุด 1,000 โหนด ขั้นถัดไปควรวัด `GET /api/info`, `GET /api/nodes` และเวลาอัปเดต journal ที่ผังคงที่ 300 โหนด เพื่อดูว่าส่วนใดช้าลงก่อนเปลี่ยน logic ในเครือข่าย

หลักฐานบน `app01` อยู่ที่ `C:\Nin\synapta-lab-adjacency-20261128\staged-500-v2` และ `C:\Nin\synapta-lab-adjacency-20261128\staged-500-taper` ผลและสถานะที่ดึงกลับมาอยู่ที่ `target/lab-app01-staged-500-result.json`, `target/lab-app01-staged-500-journal-status.json`, `target/lab-app01-staged-500-taper-result.json`, `target/lab-app01-staged-500-taper-final-samples.jsonl` และ `target/lab-app01-staged-500-taper-journal-status.json` การรันตรวจสคริปต์ครั้งแรกถูกตัดออกเพราะ PowerShell 5 นับผล JSON แบบ array เป็นหนึ่งรายการ แก้เฉพาะตัวเก็บผลแล้วรันใหม่ ตรวจแล้วว่าไม่มีโปรเซสทดสอบเหลือบน `app01`

### วิเคราะห์ร่วมกับ Claude เรื่อง CPU และ API

- Claude และ Codex คำนวณจากผลต่าง CPU time ในช่วงที่ลิงก์ครบของรอบชุดละ 10 ได้ **0.32, 1.30, 2.73 และ 3.40 คอร์** ที่ 50, 100, 150 และ 200 โหนดตามลำดับ ที่ 250–290 โหนดอยู่ที่ 3.74–3.91 คอร์ หน้าต่างตัวอย่างแต่ละช่วงยาว 9–15 วินาที จุดก่อน CPU อิ่มมีน้อย แต่โหลดเพิ่มเร็วกว่าจำนวนลิงก์ที่เพิ่มตามจำนวนโหนด
- ผู้ต้องสงสัยหลักคือ advert ที่แต่ละโหนดส่งใหม่ทุก 5 วินาที ในผังที่เชื่อมกัน advert ใหม่ไปถึงโหนดจำนวนมาก ผู้รับตรวจลายเซ็น อัปเดต registry และส่งต่อ ใน Lab งานนี้ยังสร้าง trace ประกอบด้วย Codex ตรวจท้าย `staged-500-taper\lab-trace.jsonl` บน app01 พบ 223,998 รายการระหว่าง 13:07:16–13:07:24 UTC ทั้งหมดเป็นเหตุการณ์ส่งหรือรับ `advert` ไฟล์เดียวกันมีบันทึกช่วงข้อมูลขาดหาย 6 ครั้ง จึงใช้หลักฐานนี้ระบุชนิด traffic ที่ยังไหลอยู่ได้ แต่ยังแยกสัดส่วน CPU ของ protocol กับ trace/บันทึกไฟล์ไม่ได้
- `GET /api/nodes` อ่านทุกโหนดผ่าน `Lab::nodes()` ซึ่งถือ mutex ของรายการโหนดขณะอ่าน registry ของแต่ละโหนด `ready_links()` ไล่ดู peer ที่โหนดนั้นรู้จักรวมถึงปลายทางข้ามวง API เก็บ snapshot ก่อนแปลง JSON และส่ง HTTP ส่วน journal ใช้ snapshot นี้ได้ถ้าอายุต่ำกว่า 1 วินาที หรือคำนวณเองเมื่อข้อมูลเก่ากว่านั้น ไฟล์ที่เขียนสำเร็จช่วงท้ายจึงยืนยันสถานะของลิงก์ครั้งหนึ่ง ส่วนตำแหน่งที่ HTTP ช้าและระยะเวลาที่ลิงก์อยู่ครบยังต้องวัดแยก
- พบคำเตือนคิวส่งเต็ม 137 ครั้งก่อนเริ่มชุด 300 และศูนย์ครั้งระหว่างชุด 300 ในรอบชุดละ 10 ส่วนรอบชุดละ 50 พบ 286 ครั้งระหว่างชุด 300 ทั้งสองรอบอ่านสถานะหมดเวลา จึงต้องหาปัจจัยอื่นนอกเหนือจากคิวส่งเต็มด้วย
- ทดสอบแยกสาเหตุด้วย build เดิมโดยคงผังที่ 150, 250 และ 300 โหนด ใช้ `/api/info` วัดการตอบสนองพื้นฐาน ใช้ `/api/topology` วัดการอ่านผัง และใช้ `/api/nodes` วัดการรวบรวมสถานะ เปรียบเทียบช่วงที่เปิดและหยุด polling `/api/nodes` จดเวลา HTTP และให้เวลาแต่ละคำขอสูงสุด 60 วินาทีเพื่อเก็บความช้าหลังช่วงตัดเดิมที่ 10 วินาที จด CPU และเวลาอัปเดต `lab-status.json` ควบคู่กัน แล้วเรียก `math.add` ข้ามวงแยกจากช่วงวัด HTTP ถ้าต้องแจกแจง CPU ระหว่าง protocol กับ trace ให้เก็บตัวอย่าง CPU แยกตาม thread ก่อนเปลี่ยนค่าหรือพฤติกรรมเครือข่าย

### เปรียบเทียบวิธีกระจายสถานะสำหรับออกแบบ product

ทดสอบบน `app01` (4 คอร์, RAM 32 GiB) ด้วยผังต้นไม้เดิม 10 โหนดต่อวง เปรียบเทียบการส่ง advert ต่อทันที (`flood`, ค่าเริ่มต้น) กับการใช้ `adverts.sync` แลกเวอร์ชันและส่งเฉพาะ advert ที่ขาด (`anti-entropy`) เมื่อเริ่มลิงก์และตามรอบที่กระจายเวลาเริ่ม ลิงก์ตรงของทั้งสองแบบใช้สมาชิกวงเดียวกัน แต่ละวิธีใช้ handshake, heartbeat, การหมดอายุของ advert, relay และแบบจำลองสายหลุดชุดเดียวกัน

- `scripts/Measure-LabCommunication.ps1` ใช้รันทั้งสองแบบจากไฟล์ release เดียวกัน ใช้ `-SyncSeconds 0` สำหรับ flood และ `-SyncSeconds 5` หรือ `2` สำหรับ anti-entropy ตัว Lab เปิดตัวเลือก `--dissemination anti-entropy --sync-interval-ms <ms>` และรายงานโหมดผ่าน `/api/info`
- ระหว่างวัดเปิดทีละ 50 โหนด อ่านลิงก์แบบ passive จาก `lab-status.json` จากนั้นวัด CPU ช่วงไม่มี HTTP ประมาณ 24 วินาที และวัดเวลา `/api/info`, `/api/topology`, `/api/nodes` ในช่วงแยกที่กำหนดอย่างน้อย 35 วินาที คำขอวัด API มีเพดาน 15 วินาที ผู้วัดกับ Lab อยู่บนเครื่องเดียวกัน เวลา client จึงรวมการรอ CPU ฝั่ง client ด้วย
- ใช้ `math.add` จาก `r1-n1` ถึงโหนดปลายวงที่ลึกสุดเพื่อยืนยันงานข้ามวง จากนั้นตัดวงปลายออกที่ node bridge (`r4-n9` สำหรับ 150 และ `r8-n10` สำหรับ 300) ผ่าน Lab API แล้ววัดเวลาที่เห็นลิงก์หาย การปฏิเสธจาก routing และเวลาที่ส่งงานได้อีกหลังต่อกลับ จำนวนลิงก์เป็นรายการทิศทาง และเวลาเห็นลิงก์ครบจาก journal รวมช่วงรอ snapshot
- รอบเทียบเบื้องต้นที่ 300 โหนดใช้ `flood` ไฟล์ก่อนเพิ่มตัวเลือกการทดลอง พบครบ 3,280 ลิงก์หลายตัวอย่าง CPU 3.95 คอร์ในช่วงไม่มี HTTP และ 3.97 คอร์ในช่วงวัด API ทั้งสอง probe และการเรียกงานข้ามวงสามครั้งหมดเวลา (`comms-v3-push-300`) CPU ชุดนี้มาจากการรันที่เลิกเรียก WMI ในวงวัด รอบก่อนหน้าที่ WMI ทำให้หน้าต่างเวลาและ CPU sample เหลื่อมกันใช้เป็นหลักฐานว่า API เคยหมดเวลาเท่านั้น

ผลเทียบจาก build เดียวกันบน `app01` (`EA5E475652D3143EFB712C38AD45D620F8BFF8A465BFB8DD72EE86FAA9299EDE`)

| ภาระ | วิธี | CPU ไม่มี HTTP / มี probe (จาก 4 คอร์) | API สำเร็จ | ข้ามวง / หลังตัด / หลังต่อ | หน่วยความจำโปรเซสสูงสุด |
| --- | --- | ---: | ---: | --- | ---: |
| 150 โหนด, 1,630 ลิงก์ | Flood | 2.20 / 2.23 | 11/11 | ได้ 42 / `target_unavailable` / ได้ 42 ใน 0.55 s | 1,394 MiB |
| 150 โหนด, 1,630 ลิงก์ | Anti-entropy 5 s | 2.64 / 2.66 | 11/11 | ได้ 42 / `unreachable` / ได้ 42 ใน 3.55 s | 1,472 MiB |
| 150 โหนด, 1,630 ลิงก์ | Anti-entropy 2 s | 2.59 / 2.75 | 11/11 | ได้ 42 / `unreachable` / ได้ 42 ใน 0.33 s | 1,558 MiB |
| 300 โหนด, 3,280 ลิงก์ | Flood | 3.96 / 3.97 | 1/3 | ครั้งแรกหมดเวลา ครั้งที่สองได้ 42 ใน 6.59 s / คำขอตัดวงหมดเวลา จึงไม่มีผล fault ที่ยืนยันได้ | 3,502 MiB |
| 300 โหนด, 3,280 ลิงก์ | Anti-entropy 5 s | 3.83 / 3.84 | 8/8 | ได้ 42 / `unreachable` / ได้ 42 ใน 5.35 s | 4,448 MiB |
| เป้า 500 โหนด, 5,480 ลิงก์ | Anti-entropy 5 s | ไม่ถึงช่วงวัดหลังเปิดครบ | คำขอเพิ่มชุดจาก 350 เป็น 400 หมดเวลา | ไฟล์สุดท้ายยืนยัน 350 โหนดและ 3,830 ลิงก์ครบตามผัง ชุด 500 และการส่งงานข้ามวงที่ขนาดนี้ยังไม่ผ่านการทดสอบ | 7,285 MiB |

ที่ 150 โหนด จำนวนรายการ trace ที่ journal เดินหน้าในช่วงไม่มี HTTP ลดจาก 375,668 เหลือ 162,678 (ประมาณ 57%) เมื่อแลกสถานะเป็นรอบ แต่ CPU เพิ่มราว 20% หนึ่ง record ของ flood มักเป็น advert เดี่ยว ขณะที่ response หนึ่งรายการของ `adverts.sync` อาจมีหลาย advert ตัวเลข trace จึงเป็นจำนวนเหตุการณ์ที่สังเกตได้ ส่วน byte บนสายและเวลา CPU แยกตามฟังก์ชันยังไม่ได้วัด

เมื่อย่นรอบแลกจาก 5 เป็น 2 วินาทีที่ 150 โหนด trace เพิ่มเป็น 211,483 รายการ CPU ช่วงไม่มี HTTP อยู่ใกล้กัน และส่งงานสำเร็จตั้งแต่ probe แรกหลังต่อกลับ รอบ 5 วินาทีสำเร็จใน probe ถัดไป ตัวทดลองเว้น 3 วินาทีหลัง probe ที่ล้มเหลว ดังนั้นเวลาเหล่านี้คือเวลาที่สังเกตว่าส่งงานสำเร็จ การเปรียบเทียบมีหนึ่งรอบต่อการตั้งค่า จึงยังใช้ประมาณความแปรปรวนหรือยืนยันว่าเวลาฟื้นตัวเปลี่ยนตามสัดส่วนรอบ sync ไม่ได้

**ข้อจำกัดที่วัดแยกตามวิธี**

- **Flood** ที่ 150 โหนดใช้ CPU ต่ำกว่าและกลับมาส่งงานได้ใน probe แรกหลังต่อกลับ ที่ 300 โหนด CPU เกือบครบ 4 คอร์แม้ไม่มี HTTP และคิวส่ง advert เต็ม 2,523 ครั้งตลอดรอบ ค่าเฉลี่ย CPU 3.97 คอร์ในช่วงที่เปิด probe ใกล้เคียงกับ 3.96 คอร์ในช่วงไม่มี HTTP การตอบสนองของ Lab และเวลาส่งงานแปรปรวนมากเมื่อ CPU อิ่ม
- **Anti-entropy** กระจายงานเป็นรอบและเปลี่ยนจำนวนเฟรมที่ trace เห็น ที่ 150 โหนด CPU ยังสูงกว่า flood ส่วนที่ 300 โหนด CPU เข้าใกล้เพดาน แต่รอบที่วัดยังส่งงานและทดสอบตัดวงได้ครบ เมื่อเปิดเพิ่มจาก 350 เป็น 400 โหนด ระบบแจ้งคิวส่งเต็ม 11,622 ครั้งจากทั้งหมด 12,172 ครั้งก่อนคำขอสร้างชุดนั้นหมดเวลา ในโหมดนี้คำเตือนมาจากการส่ง advert ที่เพื่อนแจ้งว่าขาดในผล `adverts.sync` ผ่าน `link.notify` จึงเห็นว่าการซ่อมสถานะระหว่างรับโหนดใหม่ยังทำให้คิวเต็มได้ แม้จะปิดการส่งต่อ advert แบบ flood แล้ว
- ภาระร่วมที่ควรวัดต่อคือจำนวนโหนดที่ต้องรับและตรวจ advert ใหม่ทุกครั้ง และต้นทุนการอ่านรายการเวอร์ชันทั้งชุดใน `adverts.sync` ยังไม่มีผล profiling หรือ byte count สำหรับแยก CPU ระหว่างการตรวจลายเซ็น งาน registry การเข้ารหัสและการบันทึก trace ใน log ระดับ `warn` ไม่พบเฟรมเกินเพดานหรือผล sync เสียรูปตามข้อความที่ตรวจ ระดับ log นี้ไม่เก็บเหตุการณ์ purge ของ advert ที่หมดอายุ

**ความพร้อม** ใช้ Lab สำหรับทดลองและชั่งข้อแลกเปลี่ยนของการสื่อสารได้แล้ว เกณฑ์เดิมที่ 500 โหนด ลิงก์ครบ 5,480 เส้นต่อเนื่อง และส่งงานข้ามวงได้ยังไม่ผ่าน จึงมีหลักฐานไม่พอที่จะปิดเฟส sandbox เพื่อรับรองการขยายขนาดหรือเลือกวิธีสำหรับ product การทดลองถัดไปที่แยกผลได้ชัดคือจำกัดขอบเขตของ advert หรือส่งสรุปข้ามวง แล้วเทียบกับ flood ที่ทยอยส่ง โดยคงลิงก์จริงในผัง การตรวจจับสายหลุด และคำขอส่งงานแบบเดียวกัน

**รันซ้ำ** ตัววัดใช้ Windows PowerShell 5.1 (บน app01 ใช้ 5.1.14393.9685) และทดสอบกับ Lab 0.0.5/wire 4 ที่ build ด้วย Rust 1.99.1 ใช้คำสั่ง build ด้านล่าง จากนั้นใช้ตัวอย่างคำสั่ง driver จาก root ของ repo โดยเปลี่ยนเส้นทางและชื่อรอบตามเครื่อง รูปคำสั่ง PowerShell นี้เทียบเท่ากับที่ใช้บน app01 ซึ่งเรียกสคริปต์และไฟล์ release ที่คัดลอกไปยังเซิร์ฟเวอร์

```powershell
cargo build -p synapta-lab --release --locked --offline
.\scripts\Measure-LabCommunication.ps1 -LabExe .\target\release\synapta-lab.exe -OutputRoot .\target -RunName flood150 -Rings 15
.\scripts\Measure-LabCommunication.ps1 -LabExe .\target\release\synapta-lab.exe -OutputRoot .\target -RunName anti5-150 -Rings 15 -SyncSeconds 5
```

- `-LabExe` และ `-RunName` ต้องระบุ ชื่อรอบต้องไม่ซ้ำ `-Rings` ค่าเริ่มต้น 15, `-SyncSeconds` ค่าเริ่มต้น 0 สำหรับ flood, `-OutputRoot` ค่าเริ่มต้นเป็นโฟลเดอร์ของสคริปต์ และ `-RecoverySeconds` ค่าเริ่มต้น 80 หลังสั่งต่อวงกลับ สคริปต์ตั้ง `RUST_LOG=warn` สร้าง topology ใหม่ และให้ Lab ฟังที่ loopback พร้อมเลือกพอร์ตว่าง
- ผลอยู่ที่ `<OutputRoot>/<RunName>/result.json` และ `progress.jsonl` ตัวอย่างผลที่ตรวจแล้วของ anti-entropy 5 วินาทีที่ 150 โหนดคือ `invoke_before_cut=true`, `cut_routed_error=unreachable` และ `invoke_restored=true` ถ้าเห็น `A task was canceled.` ให้ดู stage และ probe ก่อนหน้าจาก `progress.jsonl` และตรวจ `lab-status.json` แยก เนื่องจาก HTTP หมดเวลาและสถานะสุดท้ายอาจต่างจากตัวอย่างล่าสุดของตัววัด
- แก้วิธีกระจาย advert ที่ `crates/synapta-core/src/discovery/flooding.rs` และ `link.rs` แก้ตัวเลือก command line ที่ `crates/synapta-lab/src/main.rs` และแก้ชุดวัดที่ `scripts/Measure-LabCommunication.ps1` ตรวจ regression ด้วย `cargo test --workspace --locked --offline` ผลรอบนี้ผ่าน 152 tests และมี official Python UTCP test ที่ตั้งไว้ให้ข้าม 1 test
- หลักฐานบน app01 อยู่ใน `C:/Nin/synapta-lab-adjacency-20261128` ที่ `communication-matrix-progress.jsonl` และโฟลเดอร์ `matrix-*` ผลที่ดึงกลับมาอยู่ที่ `target/lab-app01-communication-matrix-final.jsonl` และไฟล์ `target/lab-app01-communication-sync5-500-*` ตรวจแล้วว่าโปรเซสทดสอบหยุดครบ

## สรุปการทดสอบก่อนคุยเฟสถัดไป

ทดสอบบน `app01` (Windows Server 2016, i5‑7400, 4 คอร์, RAM 32 GiB ตามสเปก) ผังเชื่อมข้ามวงใช้โหนดสะพานและ link ที่จำลองในแต่ละวง เกณฑ์ 500 โหนดคือ 5,480 ลิงก์แบบนับทิศทางต่อเนื่องและ `math.add` ข้ามวงได้ 42 รอบเปรียบเทียบการสื่อสารตรวจเพิ่มว่า API ตอบได้และการตัดวงทำให้ส่งงานไม่ได้ก่อนกลับมาส่งสำเร็จเมื่อต่อคืน

| วิธีที่ลอง | ผลที่ยืนยันได้ | ข้อจำกัดที่เห็น |
| --- | --- | --- |
| Flood เดิม เปิดทุกโหนดพร้อมกัน | ต้นไม้ 500 โหนดขึ้นได้สูงสุด 2,060/5,480 ลิงก์ ผังสายวงใหญ่ขึ้นได้ 11,361/50,300 | พยายามต่อสายตรงข้ามวงที่ไม่มีสายร่วมกัน 181,081 ครั้งในผังต้นไม้ และการกระจาย advert ไปทั้งผังเพิ่มภาระ |
| เชื่อมตรงเฉพาะวงร่วมกัน ให้เส้นทางข้ามวงผ่าน relay | จำนวนความพยายามข้ามวงโดยตรงเหลือศูนย์ ต้นไม้ขึ้นถึง 4,600/5,480 ลิงก์ ผัง 12 โหนดส่งงาน 3 hops ได้ 42 | ที่ 500 ต้นไม้ลิงก์ลดเหลือ 3,064 และคิวเต็ม 108,885 ครั้ง ผังสายวงใหญ่หยุดที่เพดานโปรเซส 14 GiB |
| ทยอยเปิดโหนดด้วย flood | ชุดละ 50 ยืนยันถึง 250 โหนด ลดเหลือชุดละ 10 หลัง 250 ยืนยันถึง 290 โหนด | ที่ 300 journal เคยเห็น 3,280/3,280 ลิงก์ แต่ API หมดเวลา ในชุดเปรียบเทียบ flood ที่ 300 ใช้ 3.96/4 คอร์แม้ไม่มี HTTP และ API ผ่าน 1/3 |
| Anti-entropy ขอเฉพาะ advert ที่ขาดทุก 5 วินาที | ที่ 300 ได้ 3,280 ลิงก์, API 8/8, ส่งงานข้ามวงได้และครั้งแรกหลังต่อคืนที่ 5.35 วินาที | ใช้ 3.83/4 คอร์แม้ไม่มี HTTP ที่ 300 รอบเป้า 500 ครั้งแรกหยุดเมื่อเพิ่มจาก 350 ไป 400 และเกิดคำเตือนคิวเต็ม 11,622 ครั้งหลังเริ่มชุดนั้น |
| Anti-entropy 5 วินาที รันทวนที่เป้า 500 | เปิดได้ครบ 500 และ API สถานะตอบ 5/5 ในหน้าต่างวัด | journal เห็นสูงสุด 5,015/5,480 ลิงก์ที่ 500 คำขอส่งงานข้ามวงหมดเวลาทั้ง 3 ครั้ง คิวเต็ม 169,923 ครั้ง และใช้ private memory สูงสุด 12,409 MiB |
| Anti-entropy รอบ 2 วินาที | ที่ 150 ส่งงานกลับได้ในการตรวจครั้งแรกที่ 0.33 วินาที เทียบกับ 3.55 วินาทีของรอบ 5 วินาที | จำนวนเหตุการณ์ trace ช่วงไม่มี HTTP สูงขึ้น 30% เทียบกับ 5 วินาที วัดหนึ่งครั้งต่อการตั้งค่าและรอบ 2 วินาทีวัดที่ 150 โหนด |
| วงแยก ใช้เป็นกลุ่มควบคุม | 500 และ 1,000 โหนดขึ้นครบ 4,500 และ 9,000 ลิงก์ตามลำดับ ที่ 1,000 ใช้ private memory สูงสุด 972 MiB และส่งงานในวงได้ | advert และเส้นทางจำกัดอยู่ในวง จึงครอบคลุมเฉพาะทรัพยากรสำหรับผังแยกวง |

### รอบสุดท้าย — จำกัดการส่ง advert ตอนตามสถานะให้ทัน

Claude ทำตัวเลือก `--sync-batch` สำหรับ anti-entropy และ Codex รันเทียบกับรอบ 5 วินาทีเดิมบน app01 เลือกเพดาน 64 advert ต่อทิศทางในการ sync แต่ละครั้ง ฝั่งส่งการแจ้งเตือนตามคำขอจะหยุดเติมเมื่อคิวขนาด 256 ช่องเหลือที่ว่าง 64 ช่อง เพื่อเผื่อพื้นที่ให้ heartbeat และคำตอบอื่น ฝั่งตอบ `adverts.sync` เลือก advert ของโหนดที่ผู้ขอยังไม่รู้จักก่อนเมื่อมีรายการเกินเพดาน และสุ่มตัวเลือกในแต่ละกลุ่ม รายการที่ยังขาดยังถูกขอได้ในรอบต่อไป ทั้งสองโหมดยังแลกบัญชีเวอร์ชันครบชุด ใช้ signed advert, secure link, heartbeat, expiry, relay และสายจำลองชุดเดียวกัน

ตั้ง `-SyncSeconds 5 -SyncBatch 64` กับ driver เดิมเพื่อเปิดการทดลอง ค่า `-SyncBatch 0` ใช้ anti-entropy เดิมเมื่อกำหนด `-SyncSeconds` ค่าเริ่มต้นของ Lab คือ flood ใช้ `/api/info` ดู `dissemination.sync_batch` และดู `result.json` กับ `progress.jsonl` ในโฟลเดอร์ชื่อรอบ การจำกัดตามจำนวน advert เป็นเพดานต่อการแลกหนึ่งครั้ง ความจุคิวที่อ่านเป็นค่าขณะนั้น และการตามข้อมูลให้ครบอาจกินหลายรอบ

รอบ batch 64 ที่เป้า 500 ครั้งแรกขึ้นลิงก์ครบที่ 350 โหนด เมื่อเพิ่มชุด 351–400 คำขอ bulk-create ได้ `TaskCanceledException` หลังหมดเวลาฝั่ง HTTP ตรวจไฟล์ `lab-status.json` แยกหลังจบรอบแล้วพบ 350 โหนดทำงานและลิงก์ตรงกับวงทุกคู่ครบ 3,830 แม้ journal ยังบันทึก trace ต่อจากลำดับ 679,239 เป็น 3,400,876 ระหว่างรอ คำเตือนคิวเต็ม, heartbeat, handshake และ sync เป็นศูนย์ในรอบนี้ private memory สูงสุด 6,308 MiB เทียบกับ 7,285 MiB ใน anti-entropy เดิมที่หยุดช่วงเดียวกันและมีคำเตือนคิวเต็ม 12,172 ครั้ง ค่าเตือนเป็นจำนวนเหตุการณ์ที่บันทึก การหยุดเติมคิวตามเพดานทำให้ advert บางส่วนรอ sync รอบถัดไปได้

รันทวน batch 64 ด้วยไบนารีและการตั้งค่าเดิม หยุดที่คำขอชุด 351–400 เช่นเดิม journal สุดท้ายยืนยันลิงก์ตรงกับวงครบทุกคู่ที่ 350 โหนด คำเตือนทั้งสี่ประเภทเป็นศูนย์ และ private memory สูงสุด 6,366 MiB ในทั้งสองรอบ การวัดเวลา 24 วินาทีที่จำนวนโหนดคงที่และการทดสอบส่งงาน/ตัดสายที่เป้า 500 จึงยังทำไม่ได้

| 300 โหนดบน app01 | Anti-entropy 5 วินาที | Anti-entropy 5 วินาที จำกัด 64 |
| --- | --- | --- |
| ลิงก์ก่อนตัดวง | 3,280/3,280 | 3,280/3,280 |
| CPU เฉลี่ย ช่วงไม่มี HTTP / ช่วง probe จาก 4 คอร์ | 3.83 / 3.84 | 3.77 / 3.78 |
| API สถานะ | 8/8 | 8/8 |
| คำเตือนคิวเต็มตลอดรอบ | 349 | 0 |
| private memory สูงสุด | 4,448 MiB | 4,240 MiB |
| ส่ง `math.add` ก่อนตัดวง / หลังตัดวง / หลังต่อคืน | 42 / `unreachable` / 42 ใน probe ที่เวลา 5.35 วินาที | 42 / `unreachable` / 42 ใน probe ที่เวลา 5.77 วินาที |

รอบจำกัด 64 ที่ 300 โหนดมี 3,280 ลิงก์ในตัวอย่าง journal ทั้ง 48 ตัวอย่างตลอด 59.6 วินาทีในช่วงไม่มี HTTP และช่วง probe เห็นลดลงตามที่คาด 20 ลิงก์หลังตัดวงใบ และเห็นครบอีกครั้งที่ 5.82 วินาทีหลังต่อคืน ผลการส่งงานวัดเส้นทางจาก `r1-n1` ถึง `r30-n1` ทั้งสองคอลัมน์มาจากคนละ release build และวัดหนึ่งรอบต่อวิธีที่ 300 โหนด ความต่างเล็กน้อยของ CPU, RAM และเวลาฟื้นตัวจึงใช้บอกความสม่ำเสมอของแต่ละวิธีไม่ได้

ชุดสร้างโหนดของ Lab ทำงานทีละโหนดใน `api.rs` และ `lab.rs` ใช้ lock ตัวเดียวกับการอ่านรายการโหนด และใช้ runtime บนเครื่องเดียวกับ discovery และการเก็บ trace รอบนี้แสดงว่าแม้คำเตือนคิวหาย อาการสร้างโหนดค้างยังเกิดได้ ขณะที่ RAM ยังเหลือและ trace ยังเดิน ขั้นที่ต้องแยกในการออกแบบต่อคือค่าใช้จ่ายของการกระจายสถานะทั่วผังกับเวลารอของ Lab เอง ผลนี้ยังแยกสัดส่วน CPU ระหว่างการเทียบเวอร์ชัน การตรวจลายเซ็น การเขียน trace และการรอ lock ไม่ได้

**ผลสำหรับเฟสถัดไป** การส่งเป็นชุดช่วยควบคุมจำนวน advert ที่เข้าคิวต่อการแลกหนึ่งครั้ง แต่ทั้งสองแบบยังแลกบัญชีเวอร์ชันทั่วผังตามรอบ เก็บรุ่นนี้ไว้เป็นกรณีทดลองได้ เกณฑ์การส่งงานและรักษาลิงก์ที่ 500 แบบเชื่อมข้ามวงยังไม่ผ่าน และยังไม่ได้เริ่ม 1,000 แบบเชื่อมข้ามวง เริ่มคุยเรื่อง pilot ข้ามเครื่องขนาดเล็กได้โดยให้การรับรองขนาดเป็นคนละเกณฑ์ ข้อมูลที่ควรแยกเมื่อตัดสินใจเรื่อง product คือขอบเขตการกระจาย advert ต้นทุนการตามสถานะเมื่อมีโหนดใหม่ และเวลาของ API/trace ที่มาจาก Lab

ใช้ไบนารี release v0.0.5, wire 4, Rust 1.99.1 บน Windows PowerShell 5.1.14393.9685 ไบนารี batch 64 ที่ app01 มี SHA‑256 `A2D2B707A9362105BD60D0C0D92782DB179E38CF04FC42042B8B1B602BA903A0` รันจากโฟลเดอร์ `C:\Nin\synapta-lab-adjacency-20261128` โดยตั้งชื่อใหม่ทุกครั้ง รูปแบบคำสั่งตรงกับการรันบนเซิร์ฟเวอร์

```powershell
& .\Measure-LabCommunicationFinal.ps1 -LabExe .\synapta-lab-bounded.exe -RunName final-batch64-500 -Rings 50 -SyncSeconds 5 -SyncBatch 64
& .\Measure-LabCommunicationFinal.ps1 -LabExe .\synapta-lab-bounded.exe -RunName final-batch64-300 -Rings 30 -SyncSeconds 5 -SyncBatch 64
```

ไฟล์ driver ต้นฉบับคือ `scripts/Measure-LabCommunication.ps1` ตัวเลือก Lab อยู่ที่ `crates/synapta-lab/src/main.rs` และการเลือก advert อยู่ที่ `crates/synapta-core/src/discovery/flooding.rs` กับ `link.rs` ผลและ progress ที่ดึงจาก app01 อยู่ใน `target/lab-app01-final-*` ผล `cargo test --workspace --locked --offline` ผ่าน 154 ข้าม UTCP Python SDK ตามการตั้งค่าเดิม 1 รายการ ส่วน fmt, clippy และ release build ผ่าน

### TCP ข้ามเครื่อง MSI / app01 (2026-11-29)

ทดสอบสามโหนดบนเครื่องจริงสองเครื่องด้วย Rust 1.99.1, release v0.0.5 และ wire 4
`pilot-a` กับ `pilot-c` อยู่บน MSI และ `pilot-b` อยู่บน Windows Server 2016 (app01)
ลิงก์ A ↔ B ใช้ Radmin IPv4 และ B ↔ C ใช้ Radmin IPv6 โดยจำกัดให้ A กับ C เชื่อมคนละวงตาม `network.allow`
B ฟังหลาย IP และ A เรียนรู้ IP สำรองของ B จาก signed advert ก่อนสร้างลิงก์
A รู้จัก C เป็น `DISCOVERED` และรายงานเส้นทาง 2 hop ผ่าน B

| การทดสอบ | ผล |
|---|---|
| A เลือกปลายทางอัตโนมัติสำหรับ `system.echo` | C คืน payload เดิมผ่าน 2 hop |
| A ระบุ C สำหรับ `math.add` | ผล 42, `executed_by = pilot-c`, C นับการรันงานจริงใน execution counters |
| A เลือกปลายทางอัตโนมัติสำหรับ `math.add` ที่ B และ C ให้บริการ | เลือก B ที่มี 1 hop เมื่อโหลดเท่ากัน |
| ปิด C แบบ graceful แล้วระบุ C ซ้ำ | HTTP 503 `target_unavailable` ที่การอ่านครั้งแรกใน 234 ms การเรียกแบบอัตโนมัติยังได้ 42 จาก B |
| เปิด C คืน | การเรียกแบบระบุ C ได้ 42 ผ่าน 2 hop ในการตรวจครั้งแรกที่สำเร็จ 2.064 วินาทีหลังเริ่มโหนด |

บน Ethernet/Wi‑Fi ผูก listener กับ IP ทั้งสองเครื่องได้ แต่ raw TCP ระหว่าง MSI และ app01 หมดเวลาก่อน handshake
การตรวจย้อนจาก app01 ไป MSI ได้ neighbor state `Unreachable`
บน Tailscale ตรวจการเปิด listener ได้ที่ MSI การทดสอบข้ามเครื่องในรอบนี้ใช้ Radmin
ผล JSON ดาวน์โหลดได้จาก `target/network-pilot/pilot-results.json` และไบนารีที่ใช้เริ่ม pilot มี SHA-256
`860452F483E2EED6478C3279FA9E3F64F3246DC35FB6CD53BD556F33AEDB1415`

เปิด Lab ด้วย `--network-node target/network-pilot/data-a` บน MSI แล้วทดสอบจาก Chrome ผ่านหน้า **Real network**
หน้าเว็บแสดง B เป็นลิงก์ตรงและ C เป็น 2 hop ผ่าน B พร้อม IP ที่แต่ละโหนดประกาศ
ตรวจว่าคำขอใช้ token ผิดถูกปฏิเสธ จากนั้นเรียก `system.echo` แบบ Automatic และ `math.add` แบบระบุ C ได้ 42 จาก C
ตรวจการสลับกลับ Simulation และใช้ snapshot ที่เอา C ออกเพื่อตรวจว่าแบบฟอร์มคงปลายทาง C ที่ผู้ใช้ระบุไว้
ทดสอบ viewport มือถือ 390 × 844 โดยความกว้างหน้าเท่ากับ viewport และปุ่มสลับโหมดสูง 44 px

ผล `cargo test --workspace --locked --offline` ผ่าน 158 รายการ ข้าม UTCP Python SDK 1 รายการ
ตรวจ fmt, clippy แบบ `-D warnings`, release build และ syntax ของ JavaScript ผ่าน

### TCP หนึ่ง connection ต่อคู่โหนด (2026-11-29)

Lab มีโหมดทดลอง `--shared-connection` ให้ทั้งสองฝั่งส่ง request, heartbeat และแลก advert บนสายเดียวเมื่อทั้งคู่เปิดโหมดนี้ ขณะจับคู่ใช้ ID ของผู้เปิดสายและ Noise handshake hash เพื่อเลือกสายเดียวกันแม้เปิดพร้อมกัน สำหรับ daemon ใช้ `shared_connection = true` ใน `[discovery]` ซึ่งมีค่าเริ่มต้นเป็น `false`

รันบน `app01` (Windows Server 2016, i5‑7400, 4 คอร์, RAM 32 GiB) ใช้ไบนารีเดียวกันทั้งสองโหมด Lab v0.0.5, wire 4, Rust 1.99.1, SHA-256 `60A6F61C7957AB9A01672F08C46ED38F05B7E0DCBA7791B5B76888123A71DDC9` ผังเป็นต้นไม้ วงละ 10 โหนด เปิดทีละ 50 โหนด ใช้ anti-entropy ทุก 5 วินาทีและ batch 64 เก็บ journal และ trace ด้วยการตั้งค่าเดียวกัน สุ่มเวลาเริ่ม sync ตามพฤติกรรมปกติของ Lab

ตัววัดเก็บ `open_sim_connections` จาก SimNetwork โดยตรงและนับทิศทางที่พร้อมส่ง request จาก registry ทุกโหนด CPU เป็นวินาที CPU ของโปรเซสหารด้วยเวลาจริงในช่วงไม่มี HTTP ประมาณ 24 วินาที RAM รายงาน private memory และ working set ในหน้าต่างเดียวกัน รวมถึง private memory สูงสุดทั้งรอบ เวลา API วัดแยกช่วงจาก CPU หลังจากนั้นตัดสะพานวงปลายทางและเรียก `math.add` ให้ได้ 42 ก่อนตัดและหลังต่อกลับ

| 300 โหนด | สองสายต่อคู่ | สายร่วมต่อคู่ |
|---|---:|---:|
| ทิศทางพร้อมส่ง request | 3,280 | 3,280 |
| สายจำลองที่เปิด | 3,280 | 1,640 |
| CPU เฉลี่ยช่วงไม่มี HTTP (จาก 4 คอร์) | 3.69 | 3.70 |
| Private memory / working set หลังช่วงไม่มี HTTP (MiB) | 3,805 / 3,367 | 3,552 / 3,094 |
| Private memory สูงสุดทั้งรอบ (MiB) | 3,997 | 3,679 |
| สร้างโหนดชุดสุดท้าย / รอจนทิศทางครบ นับจากส่งคำขอ (วินาที) | 3.35 / 5.59 | 4.12 / 6.76 |
| ตัวอย่างต่อเนื่องที่ทิศทางครบ | 11 | 11 |
| API ตอบสำเร็จ | 11/11 | 10/10 |
| มัธยฐาน API `info` / `topology` / `nodes` (ms) | 109 / 346 / 151 | 199 / 784 / 334 |
| งานข้ามวงก่อนตัด / หลังตัด / หลังต่อกลับ | 42 / `unreachable` / 42 | 42 / `unreachable` / 42 |
| เวลาหลังต่อกลับจนส่งงานสำเร็จ / ทิศทางกลับมาครบ (วินาที) | 1.28 / 2.01 | 4.48 / 4.55 |

ที่ 300 โหนด จำนวนสายลดลง 50% และ private memory สูงสุดลดลง 8.0% CPU ช่วงไม่มี HTTP วัดได้ใกล้กัน ทั้งสองรอบมีคำขอ `adverts.sync` และ heartbeat ในทั้งสองทิศทางของทุกคู่ เลขลำดับ trace ในช่วงไม่มี HTTP เพิ่มประมาณ 625,000 และ 635,000 ตามลำดับ การวัดนี้เป็นผลรวมของโปรเซส Lab และใช้หนึ่งรอบต่อขนาดต่อโหมด

| รอบวัดแยกที่ 350 โหนด | สองสายต่อคู่ | สายร่วมต่อคู่ |
|---|---:|---:|
| ทิศทางพร้อมส่ง request / สายจำลองที่เปิด | 3,830 / 3,830 | 3,830 / 1,915 |
| CPU เฉลี่ยช่วงไม่มี HTTP (จาก 4 คอร์) | 3.95 | 3.95 |
| Private memory / working set หลังช่วงไม่มี HTTP (MiB) | 5,860 / 5,255 | 5,061 / 4,578 |
| Private memory สูงสุดทั้งรอบ (MiB) | 6,685 | 5,694 |
| สร้างโหนดชุดสุดท้าย / รอจนทิศทางครบ นับจากส่งคำขอ (วินาที) | 20.79 / 23.17 | 14.26 / 17.60 |
| ตัวอย่างต่อเนื่องที่ทิศทางครบ | 6 | 6 |
| API `info` / `topology` (ms จนหมดเวลา) | 15,223 / 15,776 | 16,666 / 16,443 |
| ส่งงานข้ามวงก่อนตัด | หมดเวลา 3/3 | หมดเวลา 3/3 |

ที่ 350 โหนด private memory สูงสุดลดลง 14.8% และทั้งสองแบบใช้ CPU เกือบครบ 4 คอร์ ตัววัดจบการทดสอบส่งงานที่ขั้นก่อนตัดสายหลังคำขอหมดเวลาทั้งสามครั้ง จุดที่ยืนยันการตอบ API และการส่งงานก่อนตัดและหลังต่อกลับได้คือ 300 โหนด

เป้า 500 โหนด ทั้งสองแบบขึ้นถึง 350 โหนดและมีเพื่อนบ้านครบทุกโหนดจากการเทียบ journal กับสมาชิกวง จำนวนทิศทางพร้อมส่ง request เท่ากันที่ 3,830 คำขอเปิดชุด 351–400 หมดเวลาทั้งสองรอบตามเพดาน HTTP 60 วินาทีของ driver ตัวอย่างสุดท้ายยังแสดง 350 โหนด จึงยังไม่มีผลที่ 400 หรือผลตามเกณฑ์ 5,480 ทิศทางห้าตัวอย่างติดกันและการส่งงานข้ามวงที่ 500

| รอบไล่ขนาดไปเป้า 500 | สองสายต่อคู่ | สายร่วมต่อคู่ |
|---|---:|---:|
| สายจำลองที่ 350 โหนด | 3,830 | 1,915 |
| สร้างชุด 301–350 / รอจนทิศทางครบ นับจากส่งคำขอ (วินาที) | 14.27 / 21.57 | 6.37 / 12.65 |
| เวลาเมื่อคำขอชุด 351–400 หมดเวลา (วินาที) | 60.98 | 62.09 |
| Private memory สูงสุดจนจบรอบ (MiB) | 6,313 | 5,400 |

รอบไล่ขนาดทั้งสองไม่มีคำเตือน handshake timeout, heartbeat timeout หรือคิวส่งเต็ม ต้นแบบมี `adverts.sync failed` 33 ครั้งด้วย `ConnectionLost` และ log ระบุการปิดสายที่แพ้การเลือกในช่วงตั้งลิงก์

ชุดทดสอบตรวจการส่ง request พร้อมกันผ่าน TCP loopback, การเลือกสายเดียวเมื่อเปิดจากทั้งสองฝั่งใน SimNetwork, heartbeat และ reconnect, การใช้สองสายเมื่อเปิดโหมดฝ่ายเดียว และ relay 3 hops หลังตัดและต่อกลับ `cargo test --workspace --locked --offline` ผ่าน 162 รายการ ข้าม UTCP Python SDK 1 รายการ ตรวจ fmt และ clippy แบบ `-D warnings` ผ่าน

**รันซ้ำ** สร้างไบนารีจาก root ของ repo แล้วรัน driver ด้วยชื่อรอบใหม่ คำสั่งบน app01 ใช้ไบนารีที่คัดลอกไปยังโฟลเดอร์การทดลองและค่าเดียวกับตัวอย่าง

```powershell
cargo build --release -p synapta-lab --locked --offline
& .\scripts\Measure-LabCommunication.ps1 -LabExe .\target\release\synapta-lab.exe -OutputRoot .\target -RunName control-300 -Rings 30 -SyncSeconds 5 -SyncBatch 64
& .\scripts\Measure-LabCommunication.ps1 -LabExe .\target\release\synapta-lab.exe -OutputRoot .\target -RunName shared-300 -Rings 30 -SyncSeconds 5 -SyncBatch 64 -SharedConnection
```

ใช้ `-Rings 35` หรือ `-Rings 50` และชื่อรอบใหม่เพื่อทดสอบ 350 โหนดหรือเป้า 500 ตามลำดับ เปิด `result.json` ดูผลรวม เวลาสร้างแต่ละชุดและเวลาตอบแต่ละ API ส่วน `progress.jsonl` มีตัวอย่างระหว่างรันและเวลาของการตัดต่อ หลักฐานบน app01 อยู่ใน `C:/Nin/synapta-lab-shared-20261129` และผลที่ดึงกลับมาอยู่ใน `target/lab-shared-connection-app01`
