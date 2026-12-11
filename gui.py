import json
import os
import subprocess
import threading
import tkinter as tk
from tkinter import filedialog, scrolledtext, ttk

HARNESS_EXE = os.path.join("target", "debug", "harness.exe")
DEMO_EXE = os.path.join("target", "debug", "demo_target.exe")

# Modern dark theme palette
BG = "#0b1120"
CARD = "#162032"
PANEL = "#1e293b"
ACCENT = "#38bdf8"
BTN_BG = "#0284c7"
GREEN = "#22c55e"
RED = "#ef4444"
AMBER = "#f59e0b"
TEXT = "#f8fafc"
MUTED = "#94a3b8"


class HarnessApp:
    def __init__(self, root: tk.Tk) -> None:
        self.root = root
        self.root.title("Systems Benchmarking & Fuzzing Harness")
        self.root.geometry("1000x740")
        self.root.configure(bg=BG)

        self._configure_styles()
        self._build_header()
        self._build_cards()
        self._build_controls()
        self._build_chart_and_console()

    def _configure_styles(self) -> None:
        style = ttk.Style()
        style.theme_use("clam")
        style.configure("TFrame", background=BG)
        style.configure("Card.TFrame", background=CARD)
        style.configure("TLabel", background=BG, foreground=TEXT, font=("Segoe UI", 10))
        style.configure("Card.TLabel", background=CARD, foreground=TEXT, font=("Segoe UI", 10))
        style.configure("Muted.TLabel", background=CARD, foreground=MUTED, font=("Segoe UI", 9))
        style.configure("Metric.TLabel", background=CARD, foreground=ACCENT, font=("Segoe UI", 15, "bold"))
        style.configure("Title.TLabel", background=BG, foreground=TEXT, font=("Segoe UI", 17, "bold"))
        style.configure("Subtitle.TLabel", background=BG, foreground=MUTED, font=("Segoe UI", 9))
        style.configure("TNotebook", background=BG, borderwidth=0)
        style.configure("TNotebook.Tab", background=CARD, foreground=TEXT, padding=(14, 7), font=("Segoe UI", 10, "bold"))
        style.map("TNotebook.Tab", background=[("selected", BTN_BG)])

    def _build_header(self) -> None:
        top = ttk.Frame(self.root, padding=(16, 12))
        top.pack(fill="x")

        title_row = ttk.Frame(top)
        title_row.pack(fill="x")
        ttk.Label(title_row, text="Systems Benchmarking & Fuzzing Harness", style="Title.TLabel").pack(side="left")
        tk.Button(
            title_row,
            text="Run Full Demo",
            command=self.run_full_demo,
            bg="#7c3aed",
            fg=TEXT,
            font=("Segoe UI", 9, "bold"),
            relief="flat",
            padx=12,
            pady=4,
        ).pack(side="right")

        ttk.Label(top, text="Rust Core (harness.exe) + Python Dashboard", style="Subtitle.TLabel").pack(anchor="w")

        row = ttk.Frame(top)
        row.pack(fill="x", pady=(8, 0))
        ttk.Label(row, text="Target .exe:").pack(side="left")
        self.target_var = tk.StringVar(value=DEMO_EXE)
        tk.Entry(row, textvariable=self.target_var, bg=CARD, fg=TEXT, insertbackground=TEXT, relief="flat", font=("Consolas", 10)).pack(
            side="left", fill="x", expand=True, padx=8, ipady=5
        )
        tk.Button(row, text="Browse .exe", command=self.browse_target, bg=PANEL, fg=TEXT, relief="flat", padx=12, pady=4).pack(side="left")

    def _build_cards(self) -> None:
        cards = ttk.Frame(self.root, padding=(16, 4))
        cards.pack(fill="x")

        self.card_vars = {}
        self.card_labels = {}
        for title, key in [
            ("Mean Latency", "mean"),
            ("Throughput", "ops"),
            ("Crashes Found", "crashes"),
            ("Last Status", "status"),
        ]:
            box = ttk.Frame(cards, style="Card.TFrame", padding=12)
            box.pack(side="left", fill="x", expand=True, padx=4)
            ttk.Label(box, text=title, style="Muted.TLabel").pack(anchor="w")
            var = tk.StringVar(value="--")
            self.card_vars[key] = var
            lbl = ttk.Label(box, textvariable=var, style="Metric.TLabel")
            lbl.pack(anchor="w", pady=(2, 0))
            self.card_labels[key] = lbl

    def _build_controls(self) -> None:
        tabs = ttk.Notebook(self.root)
        tabs.pack(fill="x", padx=16, pady=(10, 6))

        # Tab 1: Benchmark
        t1 = ttk.Frame(tabs, style="Card.TFrame", padding=12)
        tabs.add(t1, text="  1. Benchmark  ")
        self.b_iters = tk.StringVar(value="20")
        self.b_input = tk.StringVar(value="B12345")
        ttk.Label(t1, text="Iterations:", style="Card.TLabel").pack(side="left")
        tk.Entry(t1, textvariable=self.b_iters, width=8, bg=BG, fg=TEXT, insertbackground=TEXT, relief="flat").pack(side="left", padx=(6, 16), ipady=4)
        ttk.Label(t1, text="Stdin Input:", style="Card.TLabel").pack(side="left")
        tk.Entry(t1, textvariable=self.b_input, width=18, bg=BG, fg=TEXT, insertbackground=TEXT, relief="flat").pack(side="left", padx=(6, 16), ipady=4)
        tk.Button(t1, text="Run Benchmark", command=self.run_bench, bg=BTN_BG, fg=TEXT, font=("Segoe UI", 10, "bold"), relief="flat", padx=14, pady=4).pack(side="left")

        # Tab 2: Fuzzer
        t2 = ttk.Frame(tabs, style="Card.TFrame", padding=12)
        tabs.add(t2, text="  2. Fuzzer  ")
        self.f_iters = tk.StringVar(value="250")
        self.f_seed = tk.StringVar(value="FUZ[")
        self.f_timeout = tk.StringVar(value="200")
        ttk.Label(t2, text="Iterations:", style="Card.TLabel").pack(side="left")
        tk.Entry(t2, textvariable=self.f_iters, width=7, bg=BG, fg=TEXT, insertbackground=TEXT, relief="flat").pack(side="left", padx=(6, 12), ipady=4)
        ttk.Label(t2, text="Seed:", style="Card.TLabel").pack(side="left")
        tk.Entry(t2, textvariable=self.f_seed, width=12, bg=BG, fg=TEXT, insertbackground=TEXT, relief="flat").pack(side="left", padx=(6, 12), ipady=4)
        ttk.Label(t2, text="Timeout (ms):", style="Card.TLabel").pack(side="left")
        tk.Entry(t2, textvariable=self.f_timeout, width=7, bg=BG, fg=TEXT, insertbackground=TEXT, relief="flat").pack(side="left", padx=(6, 12), ipady=4)
        tk.Button(t2, text="Start Fuzzing", command=self.run_fuzz, bg=BTN_BG, fg=TEXT, font=("Segoe UI", 10, "bold"), relief="flat", padx=14, pady=4).pack(side="left")

        # Tab 3: Sanitizer / Crash Check
        t3 = ttk.Frame(tabs, style="Card.TFrame", padding=12)
        tabs.add(t3, text="  3. Sanitizer & Crash Check  ")
        self.s_input = tk.StringVar(value="FUZZ")
        self.s_timeout = tk.StringVar(value="200")
        ttk.Label(t3, text="Test Input:", style="Card.TLabel").pack(side="left")
        tk.Entry(t3, textvariable=self.s_input, width=14, bg=BG, fg=TEXT, insertbackground=TEXT, relief="flat").pack(side="left", padx=(6, 8), ipady=4)
        for preset in ("FUZZ", "HANG", "DIV0", "B123"):
            tk.Button(t3, text=preset, command=lambda p=preset: self.s_input.set(p), bg=PANEL, fg=TEXT, relief="flat", padx=8, pady=2).pack(side="left", padx=2)
        ttk.Label(t3, text="Timeout (ms):", style="Card.TLabel").pack(side="left", padx=(10, 0))
        tk.Entry(t3, textvariable=self.s_timeout, width=6, bg=BG, fg=TEXT, insertbackground=TEXT, relief="flat").pack(side="left", padx=(6, 12), ipady=4)
        tk.Button(t3, text="Run Check", command=self.run_san, bg=BTN_BG, fg=TEXT, font=("Segoe UI", 10, "bold"), relief="flat", padx=14, pady=4).pack(side="left")

        # Tab 4: Reports & Saved Crashes
        t4 = ttk.Frame(tabs, style="Card.TFrame", padding=12)
        tabs.add(t4, text="  4. Reports & Crashes  ")
        tk.Button(t4, text="View report.json", command=self.show_report_json, bg=BTN_BG, fg=TEXT, font=("Segoe UI", 9, "bold"), relief="flat", padx=12, pady=4).pack(side="left", padx=(0, 8))
        tk.Button(t4, text="List Saved Crashes", command=self.show_crashes, bg=PANEL, fg=TEXT, font=("Segoe UI", 9, "bold"), relief="flat", padx=12, pady=4).pack(side="left")

    def _build_chart_and_console(self) -> None:
        # Visual Latency Bar Canvas
        chart_frame = ttk.Frame(self.root, style="Card.TFrame", padding=10)
        chart_frame.pack(fill="x", padx=16, pady=(4, 6))
        ttk.Label(chart_frame, text="Latency Breakdown (Min / Median / Mean / Max)", style="Muted.TLabel").pack(anchor="w")
        self.chart = tk.Canvas(chart_frame, height=84, bg="#020617", highlightthickness=0)
        self.chart.pack(fill="x", pady=(4, 0))

        # Console Output
        frame = ttk.Frame(self.root, padding=(16, 4, 16, 14))
        frame.pack(fill="both", expand=True)

        bar = ttk.Frame(frame)
        bar.pack(fill="x", pady=(0, 6))
        self.status_bar = tk.StringVar(value="Ready — Rust Core: target\\debug\\harness.exe")
        ttk.Label(bar, textvariable=self.status_bar).pack(side="left")
        tk.Button(bar, text="Run cargo test", command=self.run_tests, bg=PANEL, fg=TEXT, relief="flat", padx=10, pady=2).pack(side="right", padx=(6, 0))
        tk.Button(bar, text="Clear", command=self.clear_log, bg=PANEL, fg=TEXT, relief="flat", padx=10, pady=2).pack(side="right")

        self.log = scrolledtext.ScrolledText(frame, bg="#020617", fg="#e2e8f0", font=("Consolas", 10), relief="flat", state="disabled")
        self.log.pack(fill="both", expand=True)

    def draw_latency_chart(self, mn: float, med: float, mean: float, mx: float) -> None:
        self.chart.delete("all")
        w = max(self.chart.winfo_width(), 600)
        top_max = max(mx, 1.0)
        bars = [
            ("Min", mn, GREEN),
            ("Median", med, ACCENT),
            ("Mean", mean, "#818cf8"),
            ("Max", mx, AMBER),
        ]
        for idx, (label, val, color) in enumerate(bars):
            y = 8 + idx * 18
            bar_w = int(((w - 220) * val) / top_max)
            self.chart.create_text(10, y + 6, anchor="w", text=f"{label:<6}", fill=MUTED, font=("Consolas", 9))
            self.chart.create_rectangle(75, y, 75 + max(bar_w, 4), y + 12, fill=color, outline="")
            self.chart.create_text(82 + max(bar_w, 4), y + 6, anchor="w", text=f"{val:.1f} us", fill=TEXT, font=("Consolas", 9))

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
        self.status_bar.set("Running...")

        def worker() -> None:
            for cmd in cmds:
                self.root.after(0, lambda c=cmd: self.write_log(f"\n$ {' '.join(c)}\n"))
                proc = subprocess.run(cmd, capture_output=True, text=True)
                out = proc.stdout + proc.stderr
                self.root.after(0, lambda o=out, code=proc.returncode: self._on_done(o, code))

        threading.Thread(target=worker, daemon=True).start()

    def _on_done(self, out: str, code: int) -> None:
        self.write_log(out + "\n")
        self.status_bar.set(f"Done (exit {code})")
        self._update_cards(out)

    def _update_cards(self, out: str) -> None:
        mn = med = mean = mx = None
        for line in out.splitlines():
            if line.startswith("Mean       :"):
                val = line.split(":", 1)[1].strip()
                self.card_vars["mean"].set(val)
                mean = float(val.split()[0])
            elif line.startswith("Median     :"):
                med = float(line.split(":", 1)[1].strip().split()[0])
            elif line.startswith("Min / Max  :"):
                parts = line.split(":", 1)[1].split("/")
                mn = float(parts[0].strip().split()[0])
                mx = float(parts[1].strip().split()[0])
            elif line.startswith("Throughput :"):
                self.card_vars["ops"].set(line.split(":", 1)[1].strip())
            elif line.startswith("Crashes    :"):
                self.card_vars["crashes"].set(line.split(":", 1)[1].strip())
            elif line.startswith("Status     :"):
                st = line.split(":", 1)[1].strip()
                self.card_vars["status"].set(st)
                color = GREEN if st == "OK" else (AMBER if st == "TIMEOUT" else RED)
                self.card_labels["status"].configure(foreground=color)

        if None not in (mn, med, mean, mx):
            self.draw_latency_chart(mn, med, mean, mx)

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
            self.write_log("\nNo report.json found yet. Run Benchmark, Fuzz, or Sanitizer first.\n")
            return
        with open("report.json", "r", encoding="utf-8") as f:
            data = json.load(f)
        self.write_log("\n=== report.json ===\n" + json.dumps(data, indent=2) + "\n")

    def show_crashes(self) -> None:
        if not os.path.isdir("crashes"):
            self.write_log("\nNo crashes/ directory yet. Run Fuzzer first.\n")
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
            self.write_log(f"  {path} ({len(raw)} bytes): {raw!r}\n")


if __name__ == "__main__":
    root = tk.Tk()
    HarnessApp(root)
    root.mainloop()
