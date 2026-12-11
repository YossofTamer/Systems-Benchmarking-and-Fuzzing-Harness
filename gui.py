import os
import subprocess
import threading
import tkinter as tk
from tkinter import filedialog, scrolledtext, ttk

HARNESS_EXE = os.path.join("target", "debug", "harness.exe")
DEMO_EXE = os.path.join("target", "debug", "demo_target.exe")

# Modern dark color palette
BG = "#0f172a"
CARD = "#1e293b"
ACCENT = "#38bdf8"
BTN_BG = "#0284c7"
TEXT = "#f8fafc"
MUTED = "#94a3b8"


class HarnessApp:
    def __init__(self, root: tk.Tk) -> None:
        self.root = root
        self.root.title("Systems Benchmarking & Fuzzing Harness")
        self.root.geometry("920x660")
        self.root.configure(bg=BG)

        self._configure_styles()
        self._build_header()
        self._build_cards()
        self._build_controls()
        self._build_console()

    def _configure_styles(self) -> None:
        style = ttk.Style()
        style.theme_use("clam")
        style.configure("TFrame", background=BG)
        style.configure("Card.TFrame", background=CARD)
        style.configure("TLabel", background=BG, foreground=TEXT, font=("Segoe UI", 10))
        style.configure("Card.TLabel", background=CARD, foreground=TEXT, font=("Segoe UI", 10))
        style.configure("Muted.TLabel", background=CARD, foreground=MUTED, font=("Segoe UI", 9))
        style.configure("Metric.TLabel", background=CARD, foreground=ACCENT, font=("Segoe UI", 15, "bold"))
        style.configure("Title.TLabel", background=BG, foreground=TEXT, font=("Segoe UI", 16, "bold"))
        style.configure("TNotebook", background=BG, borderwidth=0)
        style.configure("TNotebook.Tab", background=CARD, foreground=TEXT, padding=(14, 6), font=("Segoe UI", 10, "bold"))
        style.map("TNotebook.Tab", background=[("selected", BTN_BG)])

    def _build_header(self) -> None:
        top = ttk.Frame(self.root, padding=(16, 12))
        top.pack(fill="x")

        ttk.Label(top, text="Systems Benchmarking & Fuzzing Harness", style="Title.TLabel").pack(anchor="w")

        row = ttk.Frame(top)
        row.pack(fill="x", pady=(8, 0))
        ttk.Label(row, text="Target Program:").pack(side="left")
        self.target_var = tk.StringVar(value=DEMO_EXE)
        tk.Entry(row, textvariable=self.target_var, bg=CARD, fg=TEXT, insertbackground=TEXT, relief="flat", font=("Consolas", 10)).pack(
            side="left", fill="x", expand=True, padx=8, ipady=4
        )
        tk.Button(row, text="Browse .exe", command=self.browse_target, bg=CARD, fg=TEXT, relief="flat", padx=10, pady=4).pack(side="left")

    def _build_cards(self) -> None:
        cards = ttk.Frame(self.root, padding=(16, 4))
        cards.pack(fill="x")

        self.card_vars = {}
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
            ttk.Label(box, textvariable=var, style="Metric.TLabel").pack(anchor="w", pady=(2, 0))

    def _build_controls(self) -> None:
        tabs = ttk.Notebook(self.root)
        tabs.pack(fill="x", padx=16, pady=(10, 6))

        # Tab 1: Benchmark
        t1 = ttk.Frame(tabs, style="Card.TFrame", padding=12)
        tabs.add(t1, text="  Benchmark  ")
        self.b_iters = tk.StringVar(value="20")
        self.b_input = tk.StringVar(value="B12345")
        ttk.Label(t1, text="Iterations:", style="Card.TLabel").pack(side="left")
        tk.Entry(t1, textvariable=self.b_iters, width=8, bg=BG, fg=TEXT, insertbackground=TEXT, relief="flat").pack(side="left", padx=(6, 16), ipady=3)
        ttk.Label(t1, text="Stdin Input:", style="Card.TLabel").pack(side="left")
        tk.Entry(t1, textvariable=self.b_input, width=18, bg=BG, fg=TEXT, insertbackground=TEXT, relief="flat").pack(side="left", padx=(6, 16), ipady=3)
        tk.Button(t1, text="Run Benchmark", command=self.run_bench, bg=BTN_BG, fg=TEXT, font=("Segoe UI", 10, "bold"), relief="flat", padx=14, pady=4).pack(side="left")

        # Tab 2: Fuzz
        t2 = ttk.Frame(tabs, style="Card.TFrame", padding=12)
        tabs.add(t2, text="  Fuzzer  ")
        self.f_iters = tk.StringVar(value="100")
        self.f_seed = tk.StringVar(value="aaaaFUZ_")
        self.f_timeout = tk.StringVar(value="200")
        ttk.Label(t2, text="Iterations:", style="Card.TLabel").pack(side="left")
        tk.Entry(t2, textvariable=self.f_iters, width=7, bg=BG, fg=TEXT, insertbackground=TEXT, relief="flat").pack(side="left", padx=(6, 12), ipady=3)
        ttk.Label(t2, text="Seed:", style="Card.TLabel").pack(side="left")
        tk.Entry(t2, textvariable=self.f_seed, width=14, bg=BG, fg=TEXT, insertbackground=TEXT, relief="flat").pack(side="left", padx=(6, 12), ipady=3)
        ttk.Label(t2, text="Timeout (ms):", style="Card.TLabel").pack(side="left")
        tk.Entry(t2, textvariable=self.f_timeout, width=7, bg=BG, fg=TEXT, insertbackground=TEXT, relief="flat").pack(side="left", padx=(6, 12), ipady=3)
        tk.Button(t2, text="Start Fuzzing", command=self.run_fuzz, bg=BTN_BG, fg=TEXT, font=("Segoe UI", 10, "bold"), relief="flat", padx=14, pady=4).pack(side="left")

        # Tab 3: Sanitizer / Crash Check
        t3 = ttk.Frame(tabs, style="Card.TFrame", padding=12)
        tabs.add(t3, text="  Sanitizer & Crash Check  ")
        self.s_input = tk.StringVar(value="FUZZ")
        self.s_timeout = tk.StringVar(value="200")
        ttk.Label(t3, text="Test Input (FUZZ / HANG / DIV0):", style="Card.TLabel").pack(side="left")
        tk.Entry(t3, textvariable=self.s_input, width=16, bg=BG, fg=TEXT, insertbackground=TEXT, relief="flat").pack(side="left", padx=(6, 12), ipady=3)
        ttk.Label(t3, text="Timeout (ms):", style="Card.TLabel").pack(side="left")
        tk.Entry(t3, textvariable=self.s_timeout, width=7, bg=BG, fg=TEXT, insertbackground=TEXT, relief="flat").pack(side="left", padx=(6, 12), ipady=3)
        tk.Button(t3, text="Run Check", command=self.run_san, bg=BTN_BG, fg=TEXT, font=("Segoe UI", 10, "bold"), relief="flat", padx=14, pady=4).pack(side="left")

    def _build_console(self) -> None:
        frame = ttk.Frame(self.root, padding=(16, 6, 16, 14))
        frame.pack(fill="both", expand=True)

        bar = ttk.Frame(frame)
        bar.pack(fill="x", pady=(0, 6))
        self.status_bar = tk.StringVar(value="Ready — Rust Core: target\\debug\\harness.exe")
        ttk.Label(bar, textvariable=self.status_bar).pack(side="left")
        tk.Button(bar, text="Run cargo test", command=self.run_tests, bg=CARD, fg=TEXT, relief="flat", padx=10, pady=2).pack(side="right", padx=(6, 0))
        tk.Button(bar, text="Clear", command=self.clear_log, bg=CARD, fg=TEXT, relief="flat", padx=10, pady=2).pack(side="right")

        self.log = scrolledtext.ScrolledText(frame, bg="#020617", fg="#e2e8f0", font=("Consolas", 10), relief="flat", state="disabled")
        self.log.pack(fill="both", expand=True)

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

    def _run_async(self, cmd: list[str]) -> None:
        self.status_bar.set("Running...")
        self.write_log(f"\n$ {' '.join(cmd)}\n")

        def worker() -> None:
            proc = subprocess.run(cmd, capture_output=True, text=True)
            out = proc.stdout + proc.stderr
            self.root.after(0, lambda: self._on_done(out, proc.returncode))

        threading.Thread(target=worker, daemon=True).start()

    def _on_done(self, out: str, code: int) -> None:
        self.write_log(out + "\n")
        self.status_bar.set(f"Done (exit {code})")
        self._update_cards(out)

    def _update_cards(self, out: str) -> None:
        for line in out.splitlines():
            if line.startswith("Mean       :"):
                self.card_vars["mean"].set(line.split(":", 1)[1].strip())
            elif line.startswith("Throughput :"):
                self.card_vars["ops"].set(line.split(":", 1)[1].strip())
            elif line.startswith("Crashes    :"):
                self.card_vars["crashes"].set(line.split(":", 1)[1].strip())
            elif line.startswith("Status     :"):
                self.card_vars["status"].set(line.split(":", 1)[1].strip())

    def run_bench(self) -> None:
        self._run_async([HARNESS_EXE, "bench", self.target_var.get(), self.b_iters.get(), self.b_input.get()])

    def run_fuzz(self) -> None:
        self._run_async([HARNESS_EXE, "fuzz", self.target_var.get(), self.f_iters.get(), self.f_seed.get(), self.f_timeout.get()])

    def run_san(self) -> None:
        self._run_async([HARNESS_EXE, "san", self.target_var.get(), self.s_input.get(), self.s_timeout.get()])

    def run_tests(self) -> None:
        self._run_async(["cargo", "test"])


if __name__ == "__main__":
    root = tk.Tk()
    HarnessApp(root)
    root.mainloop()
