import io
import json
import sys
from pathlib import Path

import numpy as np
from psd_tools import PSDImage


def fail(msg: str) -> None:
    raise AssertionError(f"psd-tools oracle failure: {msg}")


def run_self_test(sample_path: Path) -> None:
    raw = sample_path.read_bytes()
    bad_sig = bytearray(raw)
    bad_sig[0] = 0x58
    rejected_sig = False
    try:
        PSDImage.open(io.BytesIO(bad_sig))
    except Exception:
        rejected_sig = True
    if not rejected_sig:
        fail("self-test failed to reject corrupted 8BPS header")

    rejected_trunc = False
    try:
        psd = PSDImage.open(io.BytesIO(raw[:128]))
        psd.topil()
    except Exception:
        rejected_trunc = True
    if not rejected_trunc:
        fail("self-test failed to reject truncated PSD")
    print("ok   psd-tools --self-test")


def composite_over_white(rgba: np.ndarray) -> np.ndarray:
    a = rgba[..., 3:4].astype(np.float32) / 255.0
    rgb = rgba[..., :3].astype(np.float32)
    out = rgb * a + 255.0 * (1.0 - a)
    return np.clip(np.rint(out), 0, 255).astype(np.uint8)


def main() -> int:
    args = sys.argv[1:]
    self_test = "--self-test" in args
    pos = [a for a in args if not a.startswith("--")]
    if not pos:
        print("usage: oracle-psd-tools.py [--self-test] <fixtures-dir>", file=sys.stderr)
        return 2
    fixtures_dir = Path(pos[0])
    manifest = json.loads((fixtures_dir / "manifest.json").read_text(encoding="utf-8"))

    if self_test:
        run_self_test(fixtures_dir / manifest["fixtures"][0]["file"])
        return 0

    for fx in manifest["fixtures"]:
        path = fixtures_dir / fx["file"]
        psd = PSDImage.open(path)
        if psd.width != fx["width"] or psd.height != fx["height"]:
            fail(f"{fx['file']}: size {psd.width}x{psd.height} != {fx['width']}x{fx['height']}")
        if psd.depth != 8:
            fail(f"{fx['file']}: depth {psd.depth} != 8")

        layers = list(psd)
        if len(layers) != len(fx["layers"]):
            fail(f"{fx['file']}: layer count {len(layers)} != {len(fx['layers'])}")

        for layer, want in zip(layers, fx["layers"]):
            if layer.name != want["name"]:
                fail(f"{fx['file']}: layer name {layer.name!r} != {want['name']!r}")
            if bool(layer.visible) != bool(want["visible"]):
                fail(f"{fx['file']}: layer {layer.name} visible {layer.visible} != {want['visible']}")
            if abs(int(layer.opacity) - int(want["opacity"])) > 1:
                fail(f"{fx['file']}: layer {layer.name} opacity {layer.opacity} != {want['opacity']}")
            if want["empty_bbox"]:
                if layer.bbox != (0, 0, 0, 0):
                    fail(f"{fx['file']}: layer {layer.name} expected empty bbox, got {layer.bbox}")
            else:
                lpil = layer.topil()
                if lpil is None or lpil.width == 0 or lpil.height == 0:
                    fail(f"{fx['file']}: layer {layer.name} topil() returned empty image")

        sec5 = psd.topil()
        if sec5 is None or sec5.size != (fx["width"], fx["height"]):
            fail(f"{fx['file']}: Section 5 topil() missing or wrong size")

        recomp = psd.composite(force=True)
        if recomp is None or recomp.size != (fx["width"], fx["height"]):
            fail(f"{fx['file']}: Section 4 composite(force=True) missing or wrong size")

        sec5_rgba = np.asarray(sec5.convert("RGBA"), dtype=np.uint8)
        recomp_rgba = np.asarray(recomp.convert("RGBA"), dtype=np.uint8)

        if fx["transparent"]:
            alpha_diff = np.abs(sec5_rgba[..., 3].astype(np.int16) - recomp_rgba[..., 3].astype(np.int16))
            max_alpha_diff = int(alpha_diff.max())
            if max_alpha_diff > 4:
                fail(f"{fx['file']}: transparent alpha mismatch max_diff={max_alpha_diff}")
            a_rgb = composite_over_white(sec5_rgba)
            b_rgb = composite_over_white(recomp_rgba)
        else:
            a_rgb = sec5_rgba[..., :3]
            b_rgb = recomp_rgba[..., :3]

        diff = np.abs(a_rgb.astype(np.int16) - b_rgb.astype(np.int16))
        max_diff = int(diff.max())
        mean_diff = float(diff.mean())
        if max_diff > 6 or mean_diff > 1.0:
            fail(
                f"{fx['file']}: Section 4 vs Section 5 composite diverged "
                f"(max_diff={max_diff}, mean_diff={mean_diff:.4f})"
            )
        print(
            f"ok   psd-tools: {fx['file']} "
            f"(sec4-vs-sec5 max_diff={max_diff}, mean_diff={mean_diff:.4f})"
        )
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
