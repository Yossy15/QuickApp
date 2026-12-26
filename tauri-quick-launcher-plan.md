# แผนการพัฒนาระบบ: Minimal Quick App Launcher (Tauri v2)

เอกสารนี้สรุปสถาปัตยกรรม การออกแบบระบบ และแผนการพัฒนา (Roadmap) สำหรับโปรแกรม **Quick App Launcher** ขนาดเล็ก สไตล์ Minimal ที่ทำงานได้ข้ามแพลตฟอร์มทั้ง **Windows** และ **Ubuntu (Linux)** โดยใช้ **Tauri v2** (Rust + Web Frontend)

---

## 1. ภาพรวมโปรเจกต์ (Project Overview)

* **เป้าหมาย:** สร้างเครื่องมือเรียกใช้งานโปรแกรมด่วนผ่าน Global Hotkey ที่กินทรัพยากรน้อยมาก (RAM < 30MB, ขนาดไฟล์ติดตั้ง \~5–10MB) และตอบสนองทันที (Zero-latency)
* **ฟีเจอร์หลัก:**
  1. กำหนด **Global Hotkey** ได้เอง (เช่น `Alt+Space`, `Ctrl+Alt+Q`)
  2. เลือกโปรแกรมที่ต้องการปักหมุดได้สูงสุด **6 ช่อง (Slots 1–6)**
  3. กด Hotkey เพื่อเปิด/ปิด (Toggle) หน้าต่าง Overlay แบบโปร่งแสงขนาดเล็ก
  4. ช่องที่ยังไม่ได้เลือกโปรแกรมจะแสดงสัญลักษณ์ **กากบาท (`×` หรือ `+`)** ซึ่งคลิกเพื่อเลือกโปรแกรมได้ทันที
  5. รองรับการเปิดโปรแกรมได้ทั้ง **คลิกเมาส์** และ **กดปุ่มตัวเลข `1`–`6`** บนคีย์บอร์ด
  6. ทำงานอยู่เบื้องหลังผ่าน **System Tray**

---

## 2. Tech Stack & Tauri Plugins

| ส่วนประกอบ | เทคโนโลยี / Crate | หน้าที่ |
| :--- | :--- | :--- |
| **Core Framework** | **Tauri v2** | ตัวจัดการหน้าต่าง, IPC, และ Build ข้ามแพลตฟอร์ม |
| **Frontend UI** | **HTML/CSS/JS** หรือ **SolidJS/React + Tailwind CSS** | แนะนำ SolidJS หรือ Vanilla TS เพื่อให้ไฟล์เล็กและเปิดหน้าต่างได้เร็วที่สุด |
| **Global Shortcut** | `tauri-plugin-global-shortcut` | ดักจับคีย์ลัดระดับ OS |
| **Single Instance** | `tauri-plugin-single-instance` | ป้องกันการเปิดแอปซ้ำซ้อน และใช้รับคำสั่ง CLI (จำเป็นมากสำหรับ Ubuntu Wayland) |
| **Autostart** | `tauri-plugin-autostart` | เปิดโปรแกรมอัตโนมัติเมื่อเปิดเครื่อง |
| **Dialog / FS** | `tauri-plugin-dialog`, `tauri-plugin-fs` | เปิดหน้าต่างเลือกไฟล์ `.exe` / `.desktop` และจัดการไฟล์ Config |
| **Rust Crates เสริม** | `serde`, `serde_json`, `open` | แปลงข้อมูล JSON และสั่งรันโปรแกรม |

---

## 3. โครงสร้างโปรเจกต์ (Project Structure)

```text
quick-launcher/
├── src/                        # Frontend (UI)
│   ├── index.html              # หน้าต่างหลัก (Launcher Overlay 2x3 Grid)
│   ├── settings.html           # หน้าต่างตั้งค่า (Settings & Hotkey Config)
│   ├── styles/
│   │   └── main.css            # สไตล์ Minimal & Glassmorphism
│   ├── scripts/
│   │   ├── launcher.ts         # จัดการ Event กด 1-6, Esc, คลิกช่อง
│   │   └── settings.ts         # จัดการบันทึก Hotkey, Theme, เลือกโปรแกรม
│   └── assets/
├── src-tauri/                  # Backend (Rust)
│   ├── Cargo.toml              # รายการ Crates และ Plugins
│   ├── tauri.conf.json         # ตั้งค่า Window, Tray, Permissions
│   └── src/
│       ├── main.rs             # จุดเริ่มต้นโปรแกรม
│       ├── lib.rs              # ตั้งค่า Plugins, System Tray, Global Hotkey
│       ├── config.rs           # อ่าน/เขียน config.json
│       ├── launcher.rs         # ฟังก์ชันสั่งเปิดโปรแกรม (Windows/Linux)
│       └── app_discovery.rs    # (Optional) สแกนหา .desktop / .lnk ในเครื่อง
└── package.json
```

---

## 4. โครงสร้างข้อมูล (Configuration Schema)

เก็บข้อมูลการตั้งค่าไว้ที่ Path มาตรฐานของ OS (ผ่าน `app.path().app_config_dir()`):

* **Windows:** `%APPDATA%\com.quicklauncher\config.json`
* **Ubuntu:** `~/.config/com.quicklauncher/config.json`

### ตัวอย่าง `config.json`

```json
{
  "hotkey": "Alt+Space",
  "theme": "dark",
  "position": "cursor",
  "launch_on_boot": true,
  "slots": [
    {
      "id": 1,
      "name": "VS Code",
      "exec_path": "/usr/bin/code",
      "args": [],
      "icon_data": null
    },
    {
      "id": 2,
      "name": "Terminal",
      "exec_path": "gnome-terminal",
      "args": [],
      "icon_data": null
    },
    { "id": 3, "name": null, "exec_path": null, "args": [], "icon_data": null },
    { "id": 4, "name": null, "exec_path": null, "args": [], "icon_data": null },
    { "id": 5, "name": null, "exec_path": null, "args": [], "icon_data": null },
    { "id": 6, "name": null, "exec_path": null, "args": [], "icon_data": null }
  ]
}
```

---

## 5. การออกแบบ UI/UX และหน้าต่าง (Window Specifications)

### A. หน้าต่าง Overlay (Main Launcher Window)

* **ขนาด:** `280px × 190px` (แบบ 2x3 Grid)
* **คุณสมบัติใน `tauri.conf.json`:**
  * `decorations: false` (ไม่มีขอบ/แถบชื่อหน้าต่าง)
  * `transparent: true` (รองรับพื้นหลังโปร่งแสงและมุมโค้ง)
  * `alwaysOnTop: true` (ลอยอยู่เหนือทุกหน้าต่าง)
  * `skipTaskbar: true` (ไม่แสดงใน Taskbar / Dock)
  * `resizable: false`
  * `visible: false` (เริ่มต้นแบบซ่อนไว้ รอ Hotkey เรียก)
* **การทำงานของแต่ละช่อง (Slot):**
  * **มีโปรแกรม:** แสดงไอคอนตรงกลาง, ชื่อโปรแกรมสั้นๆ ด้านล่าง และเลข `1–6` จางๆ ที่มุมซ้ายบน
  * **ไม่มีโปรแกรม (Empty Slot):** แสดงกรอบเส้นประ (`border-dashed`) และไอคอนกากบาท (`×`) ตรงกลาง เมื่อคลิกจะเปิดหน้าต่างตั้งค่าให้เลือกโปรแกรมลงช่องนั้นทันที

### B. หน้าต่าง Settings

* ขนาดกะทัดรัด `420px × 480px` มีกรอบหน้าต่างปกติ
* **แท็บที่ 1 (Slots):** แสดงรายการช่อง 1–6 ให้กด Browse เลือกโปรแกรม ล้างค่า (Clear) หรือแก้ไขชื่อได้
* **แท็บที่ 2 (General):**
  * กล่องบันทึก **Hotkey** (กดปุ่มจริงบนคีย์บอร์ดเพื่อบันทึกได้เลย)
  * เลือกตำแหน่งแสดงผล: `กลางหน้าจอ (Center)` หรือ `ตามตำแหน่งเมาส์ (Cursor)`
  * เลือกธีม: `System / Dark / Light`
  * Toggle: `Start on Boot`

---

## 6. การจัดการระบบข้ามแพลตฟอร์ม (Windows vs Ubuntu)

### 1. การรันโปรแกรม (Launching Apps)

ใช้ `std::process::Command` ใน Rust เพื่อแยก Process ออกจากตัว Launcher (เมื่อปิด Launcher โปรแกรมที่เปิดไว้จะไม่ดับตาม):

* **Windows:** ใช้ `cmd /C start "" "<exec_path>"` หรือ `Command::new(path).spawn()` โดยกำหนด creation flags เพื่อไม่ให้หน้าต่าง Console ดำๆ เด้งขึ้นมา
* **Ubuntu:** ใช้ `Command::new(path).args(args).spawn()` หรือถ้าเป็นไฟล์ `.desktop` ให้ใช้คำสั่ง `gtk-launch <desktop-file-name>` หรือ Parse ค่า `Exec=` ในไฟล์

### 2. การดักจับ Hotkey บน Ubuntu (X11 vs Wayland)

* **Windows & Ubuntu (X11):** `tauri-plugin-global-shortcut` ทำงานได้สมบูรณ์แบบทันที
* **Ubuntu (Wayland):** ระบบความปลอดภัยของ Wayland บล็อกไม่ให้แอปเบื้องหลังดักคีย์ลัดตรงๆ
  * **แนวทางแก้ปัญหา (Best Practice):** ใช้ `tauri-plugin-single-instance` ร่วมกับ Argument `--toggle`
  * เมื่อผู้ใช้ตั้ง Custom Shortcut ใน **Ubuntu Settings > Keyboard > Custom Shortcuts** ให้รันคำสั่ง `quick-launcher --toggle` ตัว Single Instance จะส่งสัญญาณไปบอกแอปที่รันอยู่เบื้องหลังให้สลับสถานะ Show/Hide หน้าต่าง Overlay ได้ทันที 100%

---

## 7. ขั้นตอนการพัฒนา (Development Roadmap)

### Phase 1: Setup & Basic Shell (วันที่ 1–2)

* \[ \] ติดตั้ง Rust, Node.js และ Dependencies ของ Tauri สำหรับ Linux (`libwebkit2gtk-4.1-dev`, `libappindicator3-dev` ฯลฯ)
* \[ \] สร้างโปรเจกต์ Tauri v2 และติดตั้ง Plugins ที่จำเป็น
* \[ \] ตั้งค่าหน้าต่างหลักให้เป็น Frameless, Transparent, Always on top และซ่อนตอนเริ่มต้น
* \[ \] สร้าง System Tray Icon พร้อมเมนู `Open Launcher`, `Settings`, `Quit`

### Phase 2: Config & Core Logic (วันที่ 3–4)

* \[ \] เขียน `config.rs` สำหรับอ่าน/เขียนไฟล์ `config.json` (สร้างไฟล์เริ่มต้น 6 ช่องว่างอัตโนมัติหากยังไม่มี)
* \[ \] เขียน Rust Commands (IPC): `get_config`, `save_config`, `launch_app(slot_id)`, `update_hotkey(new_key)`
* \[ \] เชื่อมต่อ `tauri-plugin-global-shortcut` ให้สลับ Show/Hide หน้าต่าง Overlay ได้

### Phase 3: UI & Interaction (วันที่ 5–6)

* \[ \] ออกแบบหน้า **Overlay 2x3 Grid** ด้วยสไตล์ Minimal และสร้างสถานะกากบาทสำหรับช่องว่าง
* \[ \] เพิ่ม Keyboard Listener ในหน้า Overlay: กด `1`–`6` เพื่อเปิดโปรแกรม, กด `Esc` เพื่อปิดหน้าต่าง
* \[ \] เพิ่ม Event `tauri://blur` (เมื่อคลิกนอกหน้าต่าง) ให้ซ่อนหน้าต่าง Overlay อัตโนมัติ
* \[ \] สร้างหน้า **Settings** สำหรับบันทึก Hotkey และ Browse เลือกโปรแกรมลงแต่ละช่อง

### Phase 4: Polish & Cross-Platform Testing (วันที่ 7+)

* \[ \] เพิ่มฟีเจอร์แสดงหน้าต่างตรงตำแหน่งเมาส์ (Cursor Position) โดยตรวจสอบไม่ให้ล้นขอบหน้าจอ
* \[ \] เพิ่มการรองรับ `--toggle` CLI Argument สำหรับ Ubuntu Wayland
* \[ \] ทดสอบ Build และใช้งานจริงทั้งบน **Windows (.msi/.exe)** และ **Ubuntu (.deb/.AppImage)**

---

## 8. คำสั่งเริ่มต้นโปรเจกต์ (Quick Start Commands)

```bash
# 1. สร้างโปรเจกต์ Tauri v2
npm create tauri-app@latest quick-launcher

# 2. เข้าโฟลเดอร์และติดตั้ง dependencies
cd quick-launcher
npm install

# 3. เพิ่ม Plugins ที่จำเป็นฝั่ง Rust (รันในโฟลเดอร์ src-tauri)
cargo add tauri-plugin-global-shortcut
cargo add tauri-plugin-single-instance
cargo add tauri-plugin-autostart
cargo add tauri-plugin-dialog
cargo add serde serde_json

# 4. รันโหมดพัฒนา
npm run tauri dev
```