import base64
import io
import os
import subprocess
import time
from pathlib import Path
import mss
from PIL import Image
import pyautogui
import pygetwindow as gw
from fastapi import FastAPI, HTTPException, Query
from pydantic import BaseModel

app = FastAPI(title="Lumio UI Bridge")

# === ÐÐÐ¡Ð¢Ð ÐžÐ™ÐšÐ˜ ===
PROJECT_DIR = Path(r"D:\Lumio-0.3.1 - Copy")
WINDOW_TITLE = "Lumio"
REF_IMAGE_PATH = PROJECT_DIR / "ref_ui.png"
SHOTS_DIR = PROJECT_DIR / ".ui_bridge_shots"
ALLOWED_EXTS = {".plugg", ".tsx", ".ts", ".css", ".html", ".rs", ".svelte", ".js", ".json"}
# =================

tauri_proc = None
SHOTS_DIR.mkdir(parents=True, exist_ok=True)


def _is_explorer_or_editor(title: str) -> bool:
    t = title.lower()
    bad_markers = [
        "file explorer",
        "Ð¿Ñ€Ð¾Ð²Ð¾Ð´Ð½Ð¸Ðº",
        "visual studio code",
        "cursor",
        "powershell",
        "cmd.exe",
        "langflow",
        "d:\\Lumio-0.3.1 - copy",
    ]
    return any(m in t for m in bad_markers)


def find_window():
    all_wins = [w for w in gw.getAllWindows() if w.title and w.width > 50 and w.height > 50]
    candidates = [
        w for w in all_wins
        if WINDOW_TITLE.lower() in w.title.lower() and not _is_explorer_or_editor(w.title)
    ]
    if not candidates:
        raise HTTPException(
            status_code=404,
            detail=f"ÐžÐºÐ½Ð¾ Ð¿Ñ€Ð¸Ð»Ð¾Ð¶ÐµÐ½Ð¸Ñ Ñ '{WINDOW_TITLE}' Ð½Ðµ Ð½Ð°Ð¹Ð´ÐµÐ½Ð¾ (Ð¸ÑÐºÐ»ÑŽÑ‡ÐµÐ½Ñ‹ Explorer/Ñ€ÐµÐ´Ð°ÐºÑ‚Ð¾Ñ€Ñ‹)",
        )
    # ÐŸÑ€ÐµÐ´Ð¿Ð¾Ñ‡Ð¸Ñ‚Ð°ÐµÐ¼ Ñ‚Ð¾Ñ‡Ð½Ð¾Ðµ ÑÐ¾Ð²Ð¿Ð°Ð´ÐµÐ½Ð¸Ðµ Ð·Ð°Ð³Ð¾Ð»Ð¾Ð²ÐºÐ° "Lumio"
    exact = [w for w in candidates if w.title.strip().lower() == WINDOW_TITLE.lower()]
    return exact[0] if exact else candidates[0]


def grab_window_meta(win, tag: str = "shot"):
    try:
        if win.isMinimized:
            win.restore()
        win.activate()
    except Exception:
        pass
    time.sleep(0.3)

    monitor = {
        "top": max(0, win.top),
        "left": max(0, win.left),
        "width": max(1, win.width),
        "height": max(1, win.height),
    }
    with mss.mss() as sct:
        img = sct.grab(monitor)
        pil_img = Image.frombytes("RGB", img.size, img.bgra, "raw", "BGRX")
        out_path = SHOTS_DIR / f"{tag}.png"
        pil_img.save(out_path, format="PNG")

    return {
        "title": win.title,
        "left": monitor["left"],
        "top": monitor["top"],
        "width": monitor["width"],
        "height": monitor["height"],
        "saved_to": str(out_path),
    }


def _resolve_project_path(rel_or_abs: str) -> Path:
    p = Path(rel_or_abs)
    target = p if p.is_absolute() else (PROJECT_DIR / p)
    resolved = target.resolve()
    root_resolved = PROJECT_DIR.resolve()
    if resolved != root_resolved and root_resolved not in resolved.parents:
        raise HTTPException(status_code=400, detail="ÐŸÑƒÑ‚ÑŒ Ð²Ñ‹Ñ…Ð¾Ð´Ð¸Ñ‚ Ð·Ð° Ð¿Ñ€ÐµÐ´ÐµÐ»Ñ‹ Ð¿Ñ€Ð¾ÐµÐºÑ‚Ð°")
    return resolved


@app.post("/start")
def start_tauri():
    """Ð—Ð°Ð¿ÑƒÑÐºÐ°ÐµÑ‚ npm run tauri dev Ð¸ Ð¶Ð´Ñ‘Ñ‚ Ð¿Ð¾ÑÐ²Ð»ÐµÐ½Ð¸Ñ Ð¾ÐºÐ½Ð° Ð¿Ñ€Ð¸Ð»Ð¾Ð¶ÐµÐ½Ð¸Ñ Lumio."""
    global tauri_proc
    if tauri_proc is None or tauri_proc.poll() is not None:
        tauri_proc = subprocess.Popen(
            ["cmd", "/c", "npm", "run", "tauri", "dev"],
            cwd=str(PROJECT_DIR),
        )
    for _ in range(180):  # Ð´Ð¾ 180 ÑÐµÐº Ð½Ð° ÐºÐ¾Ð¼Ð¿Ð¸Ð»ÑÑ†Ð¸ÑŽ Rust
        try:
            win = find_window()
            return {
                "status": "running",
                "title": win.title,
                "width": win.width,
                "height": win.height,
            }
        except HTTPException:
            time.sleep(1)
    raise HTTPException(status_code=504, detail="Ð¢Ð°Ð¹Ð¼Ð°ÑƒÑ‚ Ð¾Ð¶Ð¸Ð´Ð°Ð½Ð¸Ñ Ð¾ÐºÐ½Ð° Lumio")


@app.get("/screenshot")
def get_screenshot():
    """Ð¡Ð½Ð¸Ð¼Ð°ÐµÑ‚ ÑÐºÑ€Ð¸Ð½ÑˆÐ¾Ñ‚ Ð¾ÐºÐ½Ð° Ð¿Ñ€Ð¸Ð»Ð¾Ð¶ÐµÐ½Ð¸Ñ Ð¸ Ð²Ð¾Ð·Ð²Ñ€Ð°Ñ‰Ð°ÐµÑ‚ Ð»Ñ‘Ð³ÐºÐ¸Ðµ Ð¼ÐµÑ‚Ð°Ð´Ð°Ð½Ð½Ñ‹Ðµ."""
    win = find_window()
    return grab_window_meta(win, tag="current")


@app.get("/screenshot_ref")
def get_ref_screenshot():
    """ÐŸÑ€Ð¾Ð²ÐµÑ€ÑÐµÑ‚ ÑÑ‚Ð°Ð»Ð¾Ð½ ref_ui.png Ð¸ Ð²Ð¾Ð·Ð²Ñ€Ð°Ñ‰Ð°ÐµÑ‚ ÐµÐ³Ð¾ Ð¼ÐµÑ‚Ð°Ð´Ð°Ð½Ð½Ñ‹Ðµ."""
    if not REF_IMAGE_PATH.exists():
        raise HTTPException(status_code=404, detail=f"Ð¤Ð°Ð¹Ð» Ð½Ðµ Ð½Ð°Ð¹Ð´ÐµÐ½: {REF_IMAGE_PATH}")
    with Image.open(REF_IMAGE_PATH) as im:
        w, h = im.size
    return {
        "exists": True,
        "path": str(REF_IMAGE_PATH),
        "width": w,
        "height": h,
        "size_bytes": REF_IMAGE_PATH.stat().st_size,
    }


class ActionReq(BaseModel):
    type: str  # "click", "type", "key", "scroll"
    x: int | None = None
    y: int | None = None
    text: str | None = None
    key: str | None = None
    amount: int | None = None


@app.post("/action")
def do_action(req: ActionReq):
    """Ð’Ñ‹Ð¿Ð¾Ð»Ð½ÑÐµÑ‚ Ð´ÐµÐ¹ÑÑ‚Ð²Ð¸Ðµ Ð²Ð½ÑƒÑ‚Ñ€Ð¸ Ð¾ÐºÐ½Ð° Ð¿Ñ€Ð¸Ð»Ð¾Ð¶ÐµÐ½Ð¸Ñ Ð¸ Ð²Ð¾Ð·Ð²Ñ€Ð°Ñ‰Ð°ÐµÑ‚ Ð¼ÐµÑ‚Ð°Ð´Ð°Ð½Ð½Ñ‹Ðµ ÑÐ¾ÑÑ‚Ð¾ÑÐ½Ð¸Ñ."""
    win = find_window()
    try:
        win.activate()
    except Exception:
        pass
    time.sleep(0.2)

    if req.type == "click" and req.x is not None and req.y is not None:
        pyautogui.click(win.left + req.x, win.top + req.y)
    elif req.type == "type" and req.text is not None:
        pyautogui.write(req.text, interval=0.03)
    elif req.type == "key" and req.key:
        pyautogui.press(req.key)
    elif req.type == "scroll" and req.amount is not None:
        pyautogui.scroll(req.amount)
    else:
        raise HTTPException(status_code=400, detail="ÐÐµÐºÐ¾Ñ€Ñ€ÐµÐºÑ‚Ð½Ð¾Ðµ Ð´ÐµÐ¹ÑÑ‚Ð²Ð¸Ðµ")

    time.sleep(0.4)
    meta = grab_window_meta(win, tag="after_action")
    meta["status"] = "ok"
    return meta


@app.get("/files")
def list_files(
    ext: str = Query(default=".plugg,.tsx,.ts,.css,.html,.rs"),
    subdir: str = Query(default=""),
):
    """Ð¡Ð¿Ð¸ÑÐ¾Ðº Ñ„Ð°Ð¹Ð»Ð¾Ð² Ð¿Ñ€Ð¾ÐµÐºÑ‚Ð° Ñ Ñ„Ð¸Ð»ÑŒÑ‚Ñ€Ð°Ñ†Ð¸ÐµÐ¹ Ð¿Ð¾ Ñ€Ð°ÑÑˆÐ¸Ñ€ÐµÐ½Ð¸ÑÐ¼ (.plugg Ð² Ð¿Ñ€Ð¸Ð¾Ñ€Ð¸Ñ‚ÐµÑ‚Ðµ)."""
    base = _resolve_project_path(subdir) if subdir else PROJECT_DIR
    if not base.exists():
        raise HTTPException(status_code=404, detail="Ð”Ð¸Ñ€ÐµÐºÑ‚Ð¾Ñ€Ð¸Ñ Ð½Ðµ Ð½Ð°Ð¹Ð´ÐµÐ½Ð°")

    wanted = {e.strip().lower() if e.strip().startswith(".") else f".{e.strip().lower()}" for e in ext.split(",") if e.strip()}
    skip_dirs = {"node_modules", "target", ".git", ".ui_bridge_shots", "dist", "build"}

    results = []
    for root, dirs, files in os.walk(base):
        dirs[:] = [d for d in dirs if d not in skip_dirs]
        for fname in files:
            fpath = Path(root) / fname
            if fpath.suffix.lower() in wanted:
                rel = str(fpath.relative_to(PROJECT_DIR))
                results.append({
                    "path": rel,
                    "ext": fpath.suffix.lower(),
                    "size": fpath.stat().st_size,
                })

    # Ð¡Ð½Ð°Ñ‡Ð°Ð»Ð° .plugg, Ð·Ð°Ñ‚ÐµÐ¼ Ð¾ÑÑ‚Ð°Ð»ÑŒÐ½Ñ‹Ðµ
    results.sort(key=lambda item: (0 if item["ext"] == ".plugg" else 1, item["path"]))
    return {"count": len(results), "files": results[:300]}


@app.get("/read_file")
def read_file(path: str):
    """Ð§Ð¸Ñ‚Ð°ÐµÑ‚ Ñ‚ÐµÐºÑÑ‚Ð¾Ð²Ñ‹Ð¹ Ñ„Ð°Ð¹Ð» (.plugg, ÐºÐ¾Ð´, ÐºÐ¾Ð½Ñ„Ð¸Ð³) Ð²Ð½ÑƒÑ‚Ñ€Ð¸ Ð¿Ñ€Ð¾ÐµÐºÑ‚Ð°."""
    target = _resolve_project_path(path)
    if not target.exists() or not target.is_file():
        raise HTTPException(status_code=404, detail=f"Ð¤Ð°Ð¹Ð» Ð½Ðµ Ð½Ð°Ð¹Ð´ÐµÐ½: {path}")
    if target.stat().st_size > 1_000_000:
        raise HTTPException(status_code=400, detail="Ð¤Ð°Ð¹Ð» ÑÐ»Ð¸ÑˆÐºÐ¾Ð¼ Ð±Ð¾Ð»ÑŒÑˆÐ¾Ð¹ (>1 ÐœÐ‘)")
    try:
        content = target.read_text(encoding="utf-8")
    except UnicodeDecodeError:
        raise HTTPException(
            status_code=415,
            detail="Ð¤Ð°Ð¹Ð» Ð½Ðµ ÑÐ²Ð»ÑÐµÑ‚ÑÑ Ñ‡Ð¸ÑÑ‚Ñ‹Ð¼ UTF-8 Ñ‚ÐµÐºÑÑ‚Ð¾Ð¼ (Ð²Ð¾Ð·Ð¼Ð¾Ð¶Ð½Ð¾ Ð°Ñ€Ñ…Ð¸Ð²/Ð±Ð¸Ð½Ð°Ñ€Ð½Ð¸Ðº .plugg)",
        )
    return {"path": path, "content": content}


class WriteFileReq(BaseModel):
    path: str
    content: str


@app.post("/write_file")
def write_file(req: WriteFileReq):
    """Ð—Ð°Ð¿Ð¸ÑÑ‹Ð²Ð°ÐµÑ‚ Ð¾Ð±Ð½Ð¾Ð²Ð»Ñ‘Ð½Ð½Ð¾Ðµ ÑÐ¾Ð´ÐµÑ€Ð¶Ð¸Ð¼Ð¾Ðµ Ð² Ñ„Ð°Ð¹Ð» Ð²Ð½ÑƒÑ‚Ñ€Ð¸ Ð¿Ñ€Ð¾ÐµÐºÑ‚Ð°."""
    target = _resolve_project_path(req.path)
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(req.content, encoding="utf-8")
    return {"status": "written", "path": req.path, "bytes": len(req.content.encode("utf-8"))}


@app.post("/stop")
def stop_tauri():
    """ÐžÑÑ‚Ð°Ð½Ð°Ð²Ð»Ð¸Ð²Ð°ÐµÑ‚ Ð¿Ñ€Ð¾Ñ†ÐµÑÑ tauri dev."""
    global tauri_proc
    if tauri_proc is not None and tauri_proc.poll() is None:
        subprocess.run(
            ["taskkill", "/F", "/T", "/PID", str(tauri_proc.pid)], check=False
        )
        tauri_proc = None
    return {"status": "stopped"}


if __name__ == "__main__":
    import uvicorn
    uvicorn.run(app, host="0.0.0.0", port=8765)
