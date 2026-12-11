import json
import os
import subprocess
import threading
import time
import tkinter as tk
from tkinter import filedialog, scrolledtext, ttk

HARNESS_EXE = os.path.join("target", "debug", "harness.exe")
DEMO_EXE = os.path.join("target", "debug", "demo_target.exe")

# Sleek dark dashboard palette
BG = "#070b14"
SIDEBAR = "#0f172a"
CARD = "#162033"
INPUT_BG = "#0b1120"
ACCENT = "#38bdf8"
BTN_PRIMARY = "#0284c7"
BTN_PURPLE = "#7c3aed"
GREEN = "#22c55e"
RED = "#ef4444"
AMBER = "#f59e0b"
TEXT = "#f8fafc"
MUTED = "#94a3b8"


class HarnessDashboard:
    def __init__(self, root: tk.Tk) -> None:
        self.root = root
        self.root.title("Systems Benchmarking & Fuzzing Harness — Studio")
        self.root.geometry("1180x820")
        self.root.configure(bg=BG)

        self._setup_styles()
        self._build_layout()

    def _setup_styles(self) -> None:
        style = ttk.Style()
        style.theme_use("clam")
        style.configure("TFrame", background=BG)
        style.configure("Side.TFrame", background=SIDEBAR)
        style.configure("Card.TFrame", background=CARD)
        style.configure("TLabel", background=BG, foreground=TEXT, font=("Segoe UI", 10))
        style.configure("Side.TLabel", background=SIDEBAR, foreground=TEXT, font=("Segoe UI", 10))
        style.configure("SideMuted.TLabel", background=SIDEBAR, foreground=MUTED, font=("Segoe UI", 9))
        style.configure("Card.TLabel", background=CARD, foreground=TEXT, font=("Segoe UI", 10))
        style.configure("CardMuted.TLabel", background=CARD, foreground=MUTED, font=("Segoe UI", 9))
        style.configure("Metric.TLabel", background=CARD, foreground=ACCENT, font=("Segoe UI", 15, "bold"))
        style.configure("Title.TLabel", background=BG, foreground=TEXT, font=("Segoe UI", 17, "bold"))
        style.configure("TNotebook", background=BG, borderwidth=0)
        style.configure("TNotebook.Tab", background=CARD, foreground=TEXT, padding=(14, 7), font=("Segoe UI", 10, "bold"))
        style.map("TNotebook.Tab", background=[("selected", BTN_PRIMARY)])
        style.configure("Treeview", background="#020617", foreground=TEXT, fieldbackground="#020617", rowheight=24, font=("Consolas", 9))
        style.configure("Treeview.Heading", background=CARD, foreground=ACCENT, font=("Segoe UI", 9, "bold"))
        style.configure("Horizontal.TProgressbar", troughcolor=CARD, background=ACCENT, thickness=6)

    def _build_layout(self) -> None:
        # Left Sidebar
        side = ttk.Frame(self.root, style="Side.TFrame", width=235, padding=16)
        side.pack(side="left", fill="y")
        side.pack_propagate(False)

        ttk.Label(side, text="HARNESS STUDIO", style="Side.TLabel", font=("Segoe UI", 15, "bold")).pack(anchor="w")
        ttk.Label(side, text="Rust Core + Win32 Testing", style="SideMuted.TLabel").pack(anchor="w", pady=(0, 18))

        ttk.Label(side, text="QUICK ACTIONS", style="SideMuted.TLabel").pack(anchor="w", pady=(0, 6))
        self._side_btn(side, "Run Full Demo", self.run_full_demo, BTN_PURPLE)
        self._side_btn(side, "Run Benchmark", self.run_bench, BTN_PRIMARY)
        self._side_btn(side, "Start Fuzzing", self.run_fuzz, BTN_PRIMARY)
        self._side_btn(side, "Sanitizer Check", self.run_san, BTN_PRIMARY)
        self._side_btn(side, "Run cargo test", self.run_tests, "#0f766e")

        ttk.Separator(side, orient="horizontal").pack(fill="x", pady=16)
        ttk.Label(side, text="ARTIFACTS & LOGS", style="SideMuted.TLabel").pack(anchor="w", pady=(0, 6))
        self._side_btn(side, "Inspect report.json", self.show_report_json, CARD)
        self._side_btn(side, "Inspect crashes/", self.show_crashes, CARD)
        self._side_btn(side, "Clear Console", self.clear_log, CARD)

        self.progress = ttk.Progressbar(side, mode="indeterminate", style="Horizontal.TProgressbar")
        self.progress.pack(side="bottom", fill="x", pady=(6, 0))
        self.status_var = tk.StringVar(value="Ready")
        ttk.Label(side, textvariable=self.status_var, style="SideMuted.TLabel").pack(side="bottom", anchor="w")

        # Main Content Area
        main = ttk.Frame(self.root, padding=16)
        main.pack(side="left", fill="both", expand=True)

        self._build_target_bar(main)
        self._build_metric_cards(main)
        self._build_tabs(main)
        self._build_charts(main)
        self._build_output_tabs(main)

    def _side_btn(self, parent: ttk.Frame, text: str, cmd, bg: str) -> None:
        tk.Button(
            parent, text=text, command=cmd, bg=bg, fg=TEXT,
            font=("Segoe UI", 9, "bold"), relief="flat", anchor="w", padx=12, pady=7, cursor="hand2"
        ).pack(fill="x", pady=3)

    def _build_target_bar(self, parent: ttk.Frame) -> None:
        ttk.Label(parent, text="Systems Benchmarking & Fuzzing Dashboard", style="Title.TLabel").pack(anchor="w")
        row = ttk.Frame(parent)
        row.pack(fill="x", pady=(8, 10))
        ttk.Label(row, text="Target .exe:").pack(side="left")
        self.target_var = tk.StringVar(value=DEMO_EXE)
        tk.Entry(
            row, textvariable=self.target_var, bg=CARD, fg=TEXT,
            insertbackground=TEXT, relief="flat", font=("Consolas", 10)
        ).pack(side="left", fill="x", expand=True, padx=8, ipady=5)
        tk.Button(row, text="Browse...", command=self.browse_target, bg=CARD, fg=TEXT, relief="flat", padx=12, pady=4).pack(side="left")

    def _build_metric_cards(self, parent: ttk.Frame) -> None:
        row = ttk.Frame(parent)
        row.pack(fill="x", pady=(0, 10))
        self.card_vars = {}
        self.card_labels = {}
        for title, key in [
            ("Mean Latency", "mean"),
            ("Median Latency", "median"),
            ("Throughput", "ops"),
            ("Crashes Found", "crashes"),
            ("Last Status", "status"),
        ]:
            box = ttk.Frame(row, style="Card.TFrame", padding=10)
            box.pack(side="left", fill="x", expand=True, padx=4)
            ttk.Label(box, text=title, style="CardMuted.TLabel").pack(anchor="w")
            var = tk.StringVar(value="--")
            self.card_vars[key] = var
            lbl = ttk.Label(box, textvariable=var, style="Metric.TLabel")
            lbl.pack(anchor="w", pady=(2, 0))
            self.card_labels[key] = lbl

    def _build_tabs(self, parent: ttk.Frame) -> None:
        tabs = ttk.Notebook(parent)
        tabs.pack(fill="x", pady=(0, 10))

        t1 = ttk.Frame(tabs, style="Card.TFrame", padding=12)
        tabs.add(t1, text="  Benchmark Config  ")
        self.b_iters = tk.StringVar(value="20")
        self.b_input = tk.StringVar(value="B12345")
        self._labeled_entry(t1, "Iterations:", self.b_iters, 8)
        self._labeled_entry(t1, "Stdin:", self.b_input, 18)
        tk.Button(t1, text="Run Benchmark", command=self.run_bench, bg=BTN_PRIMARY, fg=TEXT, font=("Segoe UI", 9, "bold"), relief="flat", padx=14, pady=4).pack(side="left")

        t2 = ttk.Frame(tabs, style="Card.TFrame", padding=12)
        tabs.add(t2, text="  Fuzzer Config  ")
        self.f_iters = tk.StringVar(value="250")
        self.f_seed = tk.StringVar(value="FUZ[")
        self.f_timeout = tk.StringVar(value="200")
        self._labeled_entry(t2, "Iterations:", self.f_iters, 7)
        self._labeled_entry(t2, "Seed:", self.f_seed, 12)
        self._labeled_entry(t2, "Timeout (ms):", self.f_timeout, 7)
        tk.Button(t2, text="Start Fuzzing", command=self.run_fuzz, bg=BTN_PRIMARY, fg=TEXT, font=("Segoe UI", 9, "bold"), relief="flat", padx=14, pady=4).pack(side="left")

        t3 = ttk.Frame(tabs, style="Card.TFrame", padding=12)
        tabs.add(t3, text="  Sanitizer & Crash Check  ")
        self.s_input = tk.StringVar(value="FUZZ")
        self.s_timeout = tk.StringVar(value="200")
        self._labeled_entry(t3, "Input:", self.s_input, 12)
        for preset in ("FUZZ", "HANG", "DIV0", "B123"):
            tk.Button(t3, text=preset, command=lambda p=preset: self.s_input.set(p), bg=INPUT_BG, fg=TEXT, relief="flat", padx=8, pady=2).pack(side="left", padx=2)
        self._labeled_entry(t3, "  Timeout (ms):", self.s_timeout, 6)
        tk.Button(t3, text="Run Check", command=self.run_san, bg=BTN_PRIMARY, fg=TEXT, font=("Segoe UI", 9, "bold"), relief="flat", padx=14, pady=4).pack(side="left")

    def _labeled_entry(self, parent: ttk.Frame, label: str, var: tk.StringVar, width: int) -> None:
        ttk.Label(parent, text=label, style="Card.TLabel").pack(side="left")
        tk.Entry(parent, textvariable=var, width=width, bg=INPUT_BG, fg=TEXT, insertbackground=TEXT, relief="flat").pack(side="left", padx=(6, 12), ipady=4)

    def _build_charts(self, parent: ttk.Frame) -> None:
        row = ttk.Frame(parent)
        row.pack(fill="x", pady=(0, 10))

        c1 = ttk.Frame(row, style="Card.TFrame", padding=10)
        c1.pack(side="left", fill="both", expand=True, padx=(0, 6))
        ttk.Label(c1, text="Benchmark Latency Distribution", style="CardMuted.TLabel").pack(anchor="w")
        self.lat_chart = tk.Canvas(c1, height=92, bg="#020617", highlightthickness=0)
        self.lat_chart.pack(fill="x", pady=(4, 0))

        c2 = ttk.Frame(row, style="Card.TFrame", padding=10)
        c2.pack(side="left", fill="both", expand=True, padx=(6, 0))
        ttk.Label(c2, text="Fuzzing Campaign Breakdown", style="CardMuted.TLabel").pack(anchor="w")
        self.fuzz_chart = tk.Canvas(c2, height=92, bg="#020617", highlightthickness=0)
        self.fuzz_chart.pack(fill="x", pady=(4, 0))

    def _build_output_tabs(self, parent: ttk.Frame) -> None:
        out_tabs = ttk.Notebook(parent)
        out_tabs.pack(fill="both", expand=True)

        # Tab A: Live Console
        f_log = ttk.Frame(out_tabs)
        out_tabs.add(f_log, text="  Live Console  ")
        self.log = scrolledtext.ScrolledText(f_log, bg="#020617", fg="#e2e8f0", font=("Consolas", 10), relief="flat", state="disabled")
        self.log.pack(fill="both", expand=True)

        # Tab B: Run History Table
        f_hist = ttk.Frame(out_tabs)
        out_tabs.add(f_hist, text="  Execution History  ")
        cols = ("time", "mode", "target", "summary")
        self.history = ttk.Treeview(f_hist, columns=cols, show="headings")
        for col, title, w in [("time", "Time", 90), ("mode", "Command", 110), ("target", "Target", 220), ("summary", "Summary", 420)]:
            self.history.heading(col, text=title)
            self.history.column(col, width=w)
        self.history.pack(fill="both", expand=True)

    def draw_latency_chart(self, mn: float, med: float, mean: float, mx: float) -> None:
        self.lat_chart.delete("all")
        w = max(self.lat_chart.winfo_width(), 360)
        top_max = max(mx, 1.0)
        for idx, (label, val, color) in enumerate([("Min", mn, GREEN), ("Med", med, ACCENT), ("Mean", mean, "#818cf8"), ("Max", mx, AMBER)]):
            y = 8 + idx * 20
            bar_w = int(((w - 150) * val) / top_max)
            self.lat_chart.create_text(8, y + 7, anchor="w", text=label, fill=MUTED, font=("Consolas", 9))
            self.lat_chart.create_rectangle(52, y, 52 + max(bar_w, 4), y + 13, fill=color, outline="")
            self.lat_chart.create_text(58 + max(bar_w, 4), y + 7, anchor="w", text=f"{val:.0f} us", fill=TEXT, font=("Consolas", 9))

    def draw_fuzz_chart(self, iters: int, crashes: int, timeouts: int) -> None:
        self.fuzz_chart.delete("all")
        w = max(self.fuzz_chart.winfo_width(), 360)
        ok = max(iters - crashes - timeouts, 0)
        total = max(iters, 1)
        for idx, (label, val, color) in enumerate([("Clean", ok, GREEN), ("Crash", crashes, RED), ("Hang", timeouts, AMBER)]):
            y = 12 + idx * 24
            bar_w = int(((w - 140) * val) / total)
            self.fuzz_chart.create_text(8, y + 7, anchor="w", text=label, fill=MUTED, font=("Consolas", 9))
            self.fuzz_chart.create_rectangle(58, y, 58 + max(bar_w, 4), y + 14, fill=color, outline="")
            self.fuzz_chart.create_text(64 + max(bar_w, 4), y + 7, anchor="w", text=str(val), fill=TEXT, font=("Consolas", 9))

    def browse_target(self) -> None:
        path = filedialog.askopenfilename(filetypes=[("Executables", "*.exe"), ("All files", "*.*")])
        if path:
            self.target_var.set(path)

    def clear_log(self) -> None:
        self.log.configure(state="normal")
        self.log.delete("1.0", tk.END)
        self.log.configure(state="disabled")

    def write_log(self, text: str) -> None:
        self.log.configure(state="normal")
        self.log.insert(tk.END, text)
        self.log.see(tk.END)
        self.log.configure(state="disabled")

    def _run_async(self, cmds: list[list[str]]) -> None:
        self.status_var.set("Running...")
        self.progress.start(12)

        def worker() -> None:
            for cmd in cmds:
                self.root.after(0, lambda c=cmd: self.write_log(f"\n$ {' '.join(c)}\n"))
                proc = subprocess.run(cmd, capture_output=True, text=True)
                out = proc.stdout + proc.stderr
                self.root.after(0, lambda c=cmd, o=out, code=proc.returncode: self._on_done(c, o, code))
            self.root.after(0, self.progress.stop)

        threading.Thread(target=worker, daemon=True).start()

    def _on_done(self, cmd: list[str], out: str, code: int) -> None:
        self.write_log(out + "\n")
        self.status_var.set(f"Done (exit {code})")
        summary = self._update_metrics(out)
        mode = cmd[1] if len(cmd) > 1 else cmd[0]
        tgt = os.path.basename(cmd[2]) if len(cmd) > 2 else "-"
        self.history.insert("", 0, values=(time.strftime("%H:%M:%S"), mode, tgt, summary))

    def _update_metrics(self, out: str) -> str:
        mn = med = mean = mx = None
        f_iters = f_crashes = f_timeouts = None
        summary = "Completed"
        for line in out.splitlines():
            if line.startswith("Mean       :"):
                val = line.split(":", 1)[1].strip()
                self.card_vars["mean"].set(val)
                mean = float(val.split()[0])
                summary = f"Mean {val}"
            elif line.startswith("Median     :"):
                val = line.split(":", 1)[1].strip()
                self.card_vars["median"].set(val)
                med = float(val.split()[0])
            elif line.startswith("Min / Max  :"):
                parts = line.split(":", 1)[1].split("/")
                mn = float(parts[0].strip().split()[0])
                mx = float(parts[1].strip().split()[0])
            elif line.startswith("Throughput :"):
                self.card_vars["ops"].set(line.split(":", 1)[1].strip())
            elif line.startswith("Iterations :"):
                f_iters = int(line.split(":", 1)[1].strip())
            elif line.startswith("Crashes    :"):
                f_crashes = int(line.split(":", 1)[1].strip())
                self.card_vars["crashes"].set(str(f_crashes))
                summary = f"Crashes: {f_crashes}"
            elif line.startswith("Timeouts   :"):
                f_timeouts = int(line.split(":", 1)[1].strip())
            elif line.startswith("Status     :"):
                st = line.split(":", 1)[1].strip()
                self.card_vars["status"].set(st)
                self.card_labels["status"].configure(foreground=GREEN if st == "OK" else (AMBER if st == "TIMEOUT" else RED))
                summary = f"Status: {st}"
            elif "test result:" in line:
                summary = line.strip()

        if None not in (mn, med, mean, mx):
            self.draw_latency_chart(mn, med, mean, mx)
        if None not in (f_iters, f_crashes, f_timeouts):
            self.draw_fuzz_chart(f_iters, f_crashes, f_timeouts)
        return summary

    def run_bench(self) -> None:
        self._run_async([[HARNESS_EXE, "bench", self.target_var.get(), self.b_iters.get(), self.b_input.get()]])

    def run_fuzz(self) -> None:
        self._run_async([[HARNESS_EXE, "fuzz", self.target_var.get(), self.f_iters.get(), self.f_seed.get(), self.f_timeout.get()]])

    def run_san(self) -> None:
        self._run_async([[HARNESS_EXE, "san", self.target_var.get(), self.s_input.get(), self.s_timeout.get()]])

    def run_tests(self) -> None:
        self._run_async([["cargo", "test"]])

    def run_full_demo(self) -> None:
        t = self.target_var.get()
        self._run_async([
            [HARNESS_EXE, "bench", t, "15", "B12345"],
            [HARNESS_EXE, "fuzz", t, "250", "FUZ[", "200"],
            [HARNESS_EXE, "san", t, "FUZZ", "200"],
            ["cargo", "test"],
        ])

    def show_report_json(self) -> None:
        if not os.path.exists("report.json"):
            self.write_log("\nNo report.json found yet.\n")
            return
        with open("report.json", "r", encoding="utf-8") as f:
            data = json.load(f)
        self.write_log("\n=== report.json ===\n" + json.dumps(data, indent=2) + "\n")

    def show_crashes(self) -> None:
        if not os.path.isdir("crashes"):
            self.write_log("\nNo crashes/ directory yet.\n")
            return
        files = sorted(os.listdir("crashes"))
        if not files:
            self.write_log("\ncrashes/ is empty.\n")
            return
        self.write_log("\n=== Saved Crash Reproducers ===\n")
        for name in files:
            path = os.path.join("crashes", name)
            with open(path, "rb") as f:
                raw = f.read()
            hex_str = " ".join(f"{b:02X}" for b in raw)
            self.write_log(f"  {path} ({len(raw)} bytes) | ASCII: {raw!r} | HEX: {hex_str}\n")


if __name__ == "__main__":
    root = tk.Tk()
    HarnessDashboard(root)
    root.mainloop()
