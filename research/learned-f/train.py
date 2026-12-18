"""A small network learns the world's transition, S(t+1) = f(S(t), I(t)), from examples the kernel made.

  ./medium teach --episodes 1500 --steps 8 --seed 11 --out DATA/train     (and test, long)
  python3 research/learned-f/train.py DATA [--epochs 20]

It is an experiment, not part of the engine: it asks how far a learned f gets on a 64 x 64 world of a few
objects, measured against the kernel's exact answer, one step at a time and when it runs on its own output.
Kept light on purpose: two CPU threads, the GPU if there is one, a few hundred megabytes of memory.
"""
import json, sys, time, os
import numpy as np
import torch, torch.nn as nn, torch.nn.functional as F

torch.set_num_threads(2)
torch.manual_seed(0)
data = sys.argv[1]
epochs = int(sys.argv[sys.argv.index("--epochs") + 1]) if "--epochs" in sys.argv else 20
dev = torch.device("mps" if torch.backends.mps.is_available() else "cpu")
OPS = ["create", "move", "resize", "click", "delete", "recolour"]


def load(name):
    m = json.load(open(f"{data}/{name}/meta.json"))
    e, t = m["episodes"], m["steps"]
    s = np.fromfile(f"{data}/{name}/states.u8", dtype=np.uint8).reshape(e, t + 1, 6, 64, 64)
    i = np.fromfile(f"{data}/{name}/instructions.f32", dtype="<f4").reshape(e, t, 18)
    return m, s, i


meta, S, I = load("train")
# every colour a cell can have: nothing, and each palette colour at rest and switched on
hexrgb = lambda h: [int(h[k:k + 2], 16) for k in (1, 3, 5)]
COLOURS = torch.tensor([[0, 0, 0]] + [hexrgb(c) for pair in meta["palette"] for c in pair], dtype=torch.float32, device=dev) / 255


def coords(n):
    ax = (torch.arange(64, device=dev, dtype=torch.float32) + 0.5) / 64
    return ax.view(1, 1, 1, 64).expand(n, 1, 64, 64), ax.view(1, 1, 64, 1).expand(n, 1, 64, 64)


class Block(nn.Module):
    def __init__(self, a, b):
        super().__init__()
        self.c1, self.c2 = nn.Conv2d(a, b, 3, padding=1), nn.Conv2d(b, b, 3, padding=1)
        self.n1, self.n2 = nn.GroupNorm(8, b), nn.GroupNorm(8, b)

    def forward(self, x):
        return F.silu(self.n2(self.c2(F.silu(self.n1(self.c1(x))))))


class Net(nn.Module):
    """A small U-Net. The instruction reaches every cell (as channels) and the middle (as a vector)."""

    def __init__(self, w=(32, 64, 96, 128)):
        super().__init__()
        self.inp = Block(6 + 18 + 3, w[0])
        self.down = nn.ModuleList([Block(w[k], w[k + 1]) for k in range(3)])
        self.mid = Block(w[3] + 64, w[3])
        self.ins = nn.Sequential(nn.Linear(18, 64), nn.SiLU(), nn.Linear(64, 64))
        self.up = nn.ModuleList([Block(w[k + 1] + w[k], w[k]) for k in (2, 1, 0)])
        self.out = nn.Conv2d(w[0], 6, 1)

    def forward(self, s, i):
        n = s.shape[0]
        gx, gy = coords(n)
        # where the pointer is, as a soft spot on the grid
        spot = torch.exp(-(((gx - i[:, 6].view(n, 1, 1, 1)) ** 2 + (gy - i[:, 7].view(n, 1, 1, 1)) ** 2) / (2 * (1.5 / 64) ** 2)))
        x = self.inp(torch.cat([s, i.view(n, 18, 1, 1).expand(n, 18, 64, 64), gx, gy, spot], 1))
        skips = []
        for d in self.down:
            skips.append(x)
            x = d(F.avg_pool2d(x, 2))
        x = self.mid(torch.cat([x, self.ins(i).view(n, 64, 1, 1).expand(n, 64, 8, 8)], 1))
        for u in self.up:
            x = u(torch.cat([F.interpolate(x, scale_factor=2, mode="nearest"), skips.pop()], 1))
        return self.out(x)


def snap(logits):
    """The network's answer put back onto states that can exist: each cell takes the nearest real colour,
    and the three marks are yes or no. A state is discrete, so this is reading the answer, not helping it."""
    p = torch.sigmoid(logits)
    d = ((p[:, :3].permute(0, 2, 3, 1).unsqueeze(3) - COLOURS.view(1, 1, 1, -1, 3)) ** 2).sum(-1)
    rgb = COLOURS[d.argmin(-1)].permute(0, 3, 1, 2)
    return torch.cat([rgb, (p[:, 3:] > 0.5).float()], 1)


def to_dev(s, i):
    return torch.from_numpy(s).to(dev).float() / 255, torch.from_numpy(i).to(dev)


def evaluate(net, s, i, own_output):
    """Per step: share of cells right, share of the cells that had to change that are right, share of whole
    states exactly right. With own_output the network is given its own last answer, never the truth again."""
    net.eval()
    e, t = i.shape[:2]
    cell, changed, exact, by_op = np.zeros(t), np.zeros(t), np.zeros(t), {o: [0, 0] for o in OPS}
    with torch.no_grad():
        for a in range(0, e, 50):
            cur = None
            for k in range(t):
                before, ins = to_dev(s[a:a + 50, k], i[a:a + 50, k])
                truth = torch.from_numpy(s[a:a + 50, k + 1]).to(dev).float() / 255
                pred = snap(net(cur if own_output and cur is not None else before, ins))
                cur = pred
                ok = ((pred - truth).abs() < 0.02).all(1)
                moved = ((before - truth).abs() > 0.02).any(1)
                cell[k] += ok.float().mean((1, 2)).sum().item()
                changed[k] += ((ok & moved).float().sum((1, 2)) / moved.float().sum((1, 2)).clamp(min=1)).sum().item() + (moved.float().sum((1, 2)) == 0).float().mul(ok.all(2).all(1).float()).sum().item()
                whole = ok.all(2).all(1)
                exact[k] += whole.float().sum().item()
                if not own_output:
                    for j, o in enumerate(ins[:, :6].argmax(1).tolist()):
                        by_op[OPS[o]][0] += int(whole[j])
                        by_op[OPS[o]][1] += 1
    net.train()
    return cell / e, changed / e, exact / e, by_op


net = Net().to(dev)
print(f"device {dev}, {sum(p.numel() for p in net.parameters()):,} parameters, {S.shape[0] * I.shape[1]:,} training transitions, {epochs} epochs", flush=True)
opt = torch.optim.AdamW(net.parameters(), lr=2e-3, weight_decay=1e-4)
flat_s0, flat_s1, flat_i = S[:, :-1].reshape(-1, 6, 64, 64), S[:, 1:].reshape(-1, 6, 64, 64), I.reshape(-1, 18)
n, batch = flat_i.shape[0], 48
steps = epochs * (n // batch)
sched = torch.optim.lr_scheduler.OneCycleLR(opt, max_lr=2e-3, total_steps=steps, pct_start=0.1)
Tm, Ts, Ti = load("test")
start, step = time.time(), 0
for ep in range(epochs):
    order, tot = np.random.default_rng(ep).permutation(n), 0.0
    for b in range(0, n - batch + 1, batch):
        idx = np.sort(order[b:b + batch])
        before, ins = to_dev(flat_s0[idx], flat_i[idx])
        truth = torch.from_numpy(flat_s1[idx]).to(dev).float() / 255
        # the model also meets slightly wrong states, as its own answers will be when it runs on them
        logits = net(before, ins)
        # cells that had to change count ten times: most of every state is simply carried over
        weight = 1 + 9 * ((before - truth).abs() > 0.02).any(1, keepdim=True).float()
        loss = (F.binary_cross_entropy_with_logits(logits, truth, reduction="none") * weight).mean()
        opt.zero_grad(set_to_none=True)
        loss.backward()
        opt.step()
        sched.step()
        tot += loss.item()
        step += 1
    if ep % 2 == 1 or ep == epochs - 1:
        c, ch, ex, _ = evaluate(net, Ts[:100], Ti[:100], False)
        print(f"epoch {ep + 1:2d}  loss {tot / (n // batch):.4f}  test one step: cells {c.mean():.4f}  changed cells {ch.mean():.4f}  whole state exact {ex.mean():.3f}  ({time.time() - start:.0f}s)", flush=True)

out = {"parameters": sum(p.numel() for p in net.parameters()), "training_transitions": int(n), "epochs": epochs, "seconds": round(time.time() - start)}
c, ch, ex, by = evaluate(net, Ts, Ti, False)
out["one_step"] = {"cells": float(c.mean()), "changed_cells": float(ch.mean()), "whole_state_exact": float(ex.mean()), "by_instruction": {o: round(v[0] / max(v[1], 1), 4) for o, v in by.items()}}
for name in ("test", "long"):
    _, s, i = load(name)
    c, ch, ex, _ = evaluate(net, s, i, True)
    out[f"own_output_{i.shape[1]}_steps"] = {"whole_state_exact_at_step": [round(float(x), 3) for x in ex], "cells_at_step": [round(float(x), 4) for x in c]}
print(json.dumps(out, indent=1))
os.makedirs(f"{data}/run", exist_ok=True)
json.dump(out, open(f"{data}/run/results.json", "w"), indent=1)
torch.save(net.state_dict(), f"{data}/run/net.pt")
