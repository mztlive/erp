import { createServer, type Server } from "node:http"
import type { AddressInfo } from "node:net"

import { expect, test } from "@playwright/test"

import {
    assertBezierTrajectory,
    centerOfLocator,
    euclideanDistance,
    evaluateQuadraticBezier,
    expectHostToast,
    isMonotonicProgress,
    maxChordDeviation,
    perpendicularDistanceToSegment,
    recordNavDeliveryFlight,
    translateIframePoint,
    type CapturedDelivery,
    type DeliverySample,
    type Point,
} from "./nav-delivery"

function buildCurvedDelivery(origin: Point, target: Point, steps = 12): CapturedDelivery {
    const control: Point = {
        x: origin.x + (target.x - origin.x) * 0.35,
        y: Math.min(origin.y, target.y) - 120,
    }
    const samples: DeliverySample[] = []
    for (let i = 0; i <= steps; i += 1) {
        const progress = i / steps
        const pos = evaluateQuadraticBezier(origin, control, target, progress)
        samples.push({
            t: i * 16,
            progress,
            x: pos.x,
            y: pos.y,
            domX: pos.x,
            domY: pos.y,
        })
    }
    return {
        origin,
        control,
        target,
        reducedMotion: false,
        samples,
        pulseSeen: true,
    }
}

async function listenServer(server: Server): Promise<string> {
    await new Promise<void>((resolve) => server.listen(0, "127.0.0.1", resolve))
    const addr = server.address() as AddressInfo
    return `http://127.0.0.1:${addr.port}`
}

async function closeServer(server: Server): Promise<void> {
    server.closeAllConnections()
    await new Promise<void>((resolve, reject) =>
        server.close((error) => (error ? reject(error) : resolve())),
    )
}

function createFlightHarnessHtml(): { hostHtml: string; iframeHtml: string } {
    const iframeHtml = `<!doctype html>
<html>
<head><meta charset="utf-8"><style>
body { margin: 0; padding: 0; font-family: sans-serif; }
#iframe-trigger { position: absolute; left: 140px; top: 380px; width: 140px; height: 36px; }
</style></head>
<body>
  <button id="iframe-trigger" type="button">导出任务</button>
  <script>
    document.getElementById("iframe-trigger").addEventListener("click", (ev) => {
      const rect = ev.currentTarget.getBoundingClientRect();
      window.parent.postMessage({
        type: "launch-nav-delivery",
        origin: { x: rect.left + rect.width / 2, y: rect.top + rect.height / 2 }
      }, "*");
    });
  </script>
</body>
</html>`

    const hostHtml = `<!doctype html>
<html>
<head><meta charset="utf-8"><style>
* { box-sizing: border-box; }
body { margin: 0; padding: 0; width: 1280px; height: 720px; position: relative; font-family: sans-serif; }
#workspace-topbar-tasks-trigger {
  position: absolute; top: 14px; right: 64px; width: 40px; height: 32px;
}
#workspace-frame {
  position: absolute; left: 220px; top: 64px; width: 1020px; height: 620px; border: 1px solid #ccc;
}
#nav-delivery-active-star {
  position: fixed; width: 20px; height: 20px; transform: translate(-50%, -50%);
  pointer-events: none; background: gold; border-radius: 50%;
}
[data-slot="nav-delivery-pulse"] {
  position: fixed; width: 32px; height: 32px; transform: translate(-50%, -50%);
  pointer-events: none; border-radius: 50%;
}
</style></head>
<body>
  <header>
    <button id="workspace-topbar-tasks-trigger" data-workspace-nav="topnav-background-tasks" type="button">任务</button>
  </header>
  <iframe id="workspace-frame" data-workspace-active="true" src="/iframe"></iframe>
  <div id="overlay-root" data-slot="nav-delivery-overlay"></div>
  <div id="toast-root"></div>
  <script>
    const overlay = document.getElementById("overlay-root");
    function quad(a, c, b, t) {
      const r = 1 - t;
      return r * r * a + 2 * r * t * c + t * t * b;
    }
    window.showHostToast = (title) => {
      const toast = document.createElement("div");
      toast.setAttribute("data-slot", "toast");
      const h = document.createElement("div");
      h.setAttribute("data-slot", "toast-title");
      h.textContent = title;
      toast.appendChild(h);
      document.getElementById("toast-root").appendChild(toast);
    };
    window.addEventListener("message", (event) => {
      if (!event.data || event.data.type !== "launch-nav-delivery") return;
      const frame = document.getElementById("workspace-frame");
      const frameRect = frame.getBoundingClientRect();
      const origin = {
        x: frameRect.left + frame.clientLeft + event.data.origin.x,
        y: frameRect.top + frame.clientTop + event.data.origin.y
      };
      const targetRect = document.getElementById("workspace-topbar-tasks-trigger").getBoundingClientRect();
      const target = {
        x: targetRect.left + targetRect.width / 2,
        y: targetRect.top + targetRect.height / 2
      };
      const control = {
        x: origin.x + (target.x - origin.x) * 0.35,
        y: Math.min(origin.y, target.y) - 120
      };
      const reducedMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
      overlay.setAttribute("data-last-delivery", JSON.stringify({ origin, control, target, reducedMotion }));
      overlay.innerHTML = "";

      if (reducedMotion) {
        const star = document.createElement("span");
        star.id = "nav-delivery-active-star";
        star.setAttribute("data-slot", "nav-delivery-star");
        star.setAttribute("data-origin-x", String(origin.x));
        star.setAttribute("data-origin-y", String(origin.y));
        star.setAttribute("data-control-x", String(control.x));
        star.setAttribute("data-control-y", String(control.y));
        star.setAttribute("data-target-x", String(target.x));
        star.setAttribute("data-target-y", String(target.y));
        star.setAttribute("data-progress", "1");
        star.setAttribute("data-current-x", String(target.x));
        star.setAttribute("data-current-y", String(target.y));
        star.setAttribute("data-reduced-motion", "true");
        star.style.left = target.x + "px";
        star.style.top = target.y + "px";
        overlay.appendChild(star);

        const pulse = document.createElement("span");
        pulse.setAttribute("data-slot", "nav-delivery-pulse");
        pulse.style.left = target.x + "px";
        pulse.style.top = target.y + "px";
        overlay.appendChild(pulse);
        requestAnimationFrame(() => {
          star.remove();
        });
        return;
      }

      const star = document.createElement("span");
      star.id = "nav-delivery-active-star";
      star.setAttribute("data-slot", "nav-delivery-star");
      star.setAttribute("data-origin-x", String(origin.x));
      star.setAttribute("data-origin-y", String(origin.y));
      star.setAttribute("data-control-x", String(control.x));
      star.setAttribute("data-control-y", String(control.y));
      star.setAttribute("data-target-x", String(target.x));
      star.setAttribute("data-target-y", String(target.y));
      star.setAttribute("data-reduced-motion", "false");
      star.setAttribute("data-progress", "0");
      star.setAttribute("data-current-x", origin.x.toFixed(2));
      star.setAttribute("data-current-y", origin.y.toFixed(2));
      star.style.left = origin.x + "px";
      star.style.top = origin.y + "px";
      overlay.appendChild(star);

      const durationMs = 420;
      const start = performance.now();
      function step(now) {
        const raw = Math.max(0, Math.min(1, (now - start) / durationMs));
        const eased = 1 - Math.pow(1 - raw, 2);
        const x = quad(origin.x, control.x, target.x, eased);
        const y = quad(origin.y, control.y, target.y, eased);
        const progressAttr =
          raw <= 0
            ? "0"
            : raw >= 1
              ? "1"
              : Math.min(0.999999, Math.max(0.000001, eased)).toFixed(6);
        star.setAttribute("data-progress", progressAttr);
        star.setAttribute("data-current-x", x.toFixed(2));
        star.setAttribute("data-current-y", y.toFixed(2));
        star.style.left = x + "px";
        star.style.top = y + "px";
        if (raw < 1) {
          requestAnimationFrame(step);
        } else {
          star.remove();
          const pulse = document.createElement("span");
          pulse.setAttribute("data-slot", "nav-delivery-pulse");
          pulse.style.left = target.x + "px";
          pulse.style.top = target.y + "px";
          overlay.appendChild(pulse);
        }
      }
      requestAnimationFrame(step);
    });
  </script>
</body>
</html>`
    return { hostHtml, iframeHtml }
}

test("quadrant 1 (bottom-left -> top-right) quadratic Bezier passes", () => {
    const origin = { x: 240, y: 720 }
    const target = { x: 1280, y: 36 }
    const captured = buildCurvedDelivery(origin, target)
    assertBezierTrajectory(captured, { expectedOrigin: origin, expectedTarget: target })
    expect(maxChordDeviation(captured.samples, origin, target)).toBeGreaterThan(100)
})

test("quadrant 2 (bottom-right -> top-left) quadratic Bezier passes", () => {
    const origin = { x: 1220, y: 760 }
    const target = { x: 180, y: 40 }
    const captured = buildCurvedDelivery(origin, target)
    assertBezierTrajectory(captured, { expectedOrigin: origin, expectedTarget: target })
    expect(maxChordDeviation(captured.samples, origin, target)).toBeGreaterThan(100)
})

test("quadrant 3 (top-right -> bottom-left) quadratic Bezier passes", () => {
    const origin = { x: 1200, y: 90 }
    const target = { x: 200, y: 680 }
    const captured = buildCurvedDelivery(origin, target)
    assertBezierTrajectory(captured, { expectedOrigin: origin, expectedTarget: target })
    expect(maxChordDeviation(captured.samples, origin, target)).toBeGreaterThan(100)
})

test("quadrant 4 (top-left -> bottom-right) quadratic Bezier passes", () => {
    const origin = { x: 160, y: 110 }
    const target = { x: 1180, y: 700 }
    const captured = buildCurvedDelivery(origin, target)
    assertBezierTrajectory(captured, { expectedOrigin: origin, expectedTarget: target })
    expect(maxChordDeviation(captured.samples, origin, target)).toBeGreaterThan(100)
})

test("rejects collinear straight-line interpolation", () => {
    const origin = { x: 200, y: 650 }
    const target = { x: 1200, y: 50 }
    const samples: DeliverySample[] = Array.from({ length: 10 }, (_, idx) => {
        const progress = idx / 9
        return {
            t: idx * 16,
            progress,
            x: origin.x + (target.x - origin.x) * progress,
            y: origin.y + (target.y - origin.y) * progress,
        }
    })
    expect(maxChordDeviation(samples, origin, target)).toBeCloseTo(0, 6)
    expect(() =>
        assertBezierTrajectory(
            {
                origin,
                control: { x: 700, y: 350 },
                target,
                reducedMotion: false,
                samples,
                pulseSeen: true,
            },
            { expectedOrigin: origin, expectedTarget: target },
        ),
    ).toThrow(/deviation|collinear/i)
})

test("rejects 2-point teleportation", () => {
    const origin = { x: 300, y: 600 }
    const target = { x: 1100, y: 40 }
    const captured: CapturedDelivery = {
        origin,
        control: { x: 580, y: -80 },
        target,
        reducedMotion: false,
        samples: [
            { t: 0, progress: 0, x: origin.x, y: origin.y },
            { t: 16, progress: 1, x: target.x, y: target.y },
        ],
        pulseSeen: true,
    }
    expect(() =>
        assertBezierTrajectory(captured, { expectedOrigin: origin, expectedTarget: target }),
    ).toThrow(/at least 4 trajectory samples/i)
})

test("rejects wrong origin beyond tolerance", () => {
    const actualOrigin = { x: 400, y: 600 }
    const expectedOrigin = { x: 200, y: 600 }
    const target = { x: 1150, y: 40 }
    const captured = buildCurvedDelivery(actualOrigin, target)
    expect(() =>
        assertBezierTrajectory(captured, {
            expectedOrigin,
            expectedTarget: target,
            originTolerancePx: 28,
        }),
    ).toThrow(/origin/i)
})

test("rejects wrong target beyond tolerance", () => {
    const origin = { x: 300, y: 600 }
    const actualTarget = { x: 900, y: 40 }
    const expectedTarget = { x: 1200, y: 40 }
    const captured = buildCurvedDelivery(origin, actualTarget)
    expect(() =>
        assertBezierTrajectory(captured, {
            expectedOrigin: origin,
            expectedTarget,
            targetTolerancePx: 20,
        }),
    ).toThrow(/target/i)
})

test("rejects non-monotonic or incomplete progress", () => {
    const origin = { x: 250, y: 650 }
    const target = { x: 1200, y: 40 }
    const nonMonotonic = buildCurvedDelivery(origin, target, 8)
    nonMonotonic.samples[4]!.progress = 0.12
    expect(isMonotonicProgress(nonMonotonic.samples)).toBe(false)
    expect(() =>
        assertBezierTrajectory(nonMonotonic, { expectedOrigin: origin, expectedTarget: target }),
    ).toThrow(/monotonic/i)

    const incomplete = buildCurvedDelivery(origin, target, 8)
    incomplete.samples.pop()
    incomplete.samples.pop()
    expect(isMonotonicProgress(incomplete.samples)).toBe(false)
    expect(() =>
        assertBezierTrajectory(incomplete, { expectedOrigin: origin, expectedTarget: target }),
    ).toThrow(/monotonic/i)
})

test("handles degenerate zero-length chord cleanly", () => {
    const point = { x: 500, y: 300 }
    expect(perpendicularDistanceToSegment({ x: 503, y: 304 }, point, point)).toBe(5)
    expect(perpendicularDistanceToSegment(point, point, point)).toBe(0)
    const samples: DeliverySample[] = [
        { t: 0, progress: 0, x: 500, y: 300 },
        { t: 16, progress: 0.5, x: 500, y: 240 },
        { t: 32, progress: 1, x: 500, y: 300 },
    ]
    expect(maxChordDeviation(samples, point, point)).toBe(60)
})

test("translates iframe-local coordinates to host viewport accurately", () => {
    const iframeRect = { left: 220, top: 64 }
    const localOrigin = { x: 210, y: 398 }
    const translated = translateIframePoint(localOrigin, iframeRect)
    expect(translated).toEqual({ x: 430, y: 462 })
    expect(
        translateIframePoint(localOrigin, {
            left: 220,
            top: 64,
            clientLeft: 4,
            clientTop: 4,
        }),
    ).toEqual({ x: 434, y: 466 })
    const target = { x: 1200, y: 30 }
    const captured = buildCurvedDelivery(translated, target)
    assertBezierTrajectory(captured, {
        expectedOrigin: translated,
        expectedTarget: target,
    })
})

test("rejects DOM bounding-box center mismatch", () => {
    const origin = { x: 250, y: 650 }
    const target = { x: 1200, y: 40 }
    const captured = buildCurvedDelivery(origin, target, 8)
    captured.samples[3]!.domX = captured.samples[3]!.x + 40
    expect(() =>
        assertBezierTrajectory(captured, {
            expectedOrigin: origin,
            expectedTarget: target,
            domTolerancePx: 8,
        }),
    ).toThrow(/DOM bounding box/i)
})

test("records real DOM rAF + MutationObserver Bezier flight across iframe in Chromium", async ({
    page,
}) => {
    const { hostHtml, iframeHtml } = createFlightHarnessHtml()
    const server = createServer((req, res) => {
        res.writeHead(200, { "content-type": "text/html; charset=utf-8" })
        res.end(req.url === "/iframe" ? iframeHtml : hostHtml)
    })
    const baseUrl = await listenServer(server)
    try {
        await page.setViewportSize({ width: 1280, height: 720 })
        await page.goto(baseUrl)

        const frame = page.frameLocator('iframe[data-workspace-active="true"]')
        const triggerBtn = frame.locator("#iframe-trigger")
        const topnavBtn = page.locator("#workspace-topbar-tasks-trigger")

        const expectedOrigin = await centerOfLocator(triggerBtn)
        const expectedTarget = await centerOfLocator(topnavBtn)
        expect(euclideanDistance(expectedOrigin, { x: 430, y: 462 })).toBeLessThan(3)

        const captured = await recordNavDeliveryFlight(page, async () => {
            await triggerBtn.click()
        })

        expect(captured.pulseSeen).toBe(true)
        expect(captured.samples.length).toBeGreaterThanOrEqual(4)
        assertBezierTrajectory(captured, {
            expectedOrigin,
            expectedTarget,
        })

        await page.evaluate(() => {
            ;(window as unknown as { showHostToast: (t: string) => void }).showHostToast(
                "已提交后台处理",
            )
        })
        await expectHostToast(page, "已提交后台处理")
    } finally {
        await closeServer(server)
    }
})

test("handles prefers-reduced-motion: reduce in Chromium", async ({ page }) => {
    const { hostHtml, iframeHtml } = createFlightHarnessHtml()
    const server = createServer((req, res) => {
        res.writeHead(200, { "content-type": "text/html; charset=utf-8" })
        res.end(req.url === "/iframe" ? iframeHtml : hostHtml)
    })
    const baseUrl = await listenServer(server)
    try {
        await page.emulateMedia({ reducedMotion: "reduce" })
        await page.setViewportSize({ width: 1280, height: 720 })
        await page.goto(baseUrl)

        const frame = page.frameLocator('iframe[data-workspace-active="true"]')
        const triggerBtn = frame.locator("#iframe-trigger")
        const topnavBtn = page.locator("#workspace-topbar-tasks-trigger")

        const expectedOrigin = await centerOfLocator(triggerBtn)
        const expectedTarget = await centerOfLocator(topnavBtn)

        const captured = await recordNavDeliveryFlight(page, async () => {
            await triggerBtn.click()
        })

        expect(captured.reducedMotion).toBe(true)
        expect(captured.pulseSeen).toBe(true)
        assertBezierTrajectory(captured, {
            expectedOrigin,
            expectedTarget,
            expectReducedMotion: true,
        })
        expect(() =>
            assertBezierTrajectory(captured, {
                expectedOrigin,
                expectedTarget,
                expectReducedMotion: false,
            }),
        ).toThrow(/reducedMotion/i)
    } finally {
        await closeServer(server)
    }
})

test("rejects non-Bezier L-shape, single-point straight-line glitch, duplicate progress, and decreasing timestamps", () => {
    const origin = { x: 200, y: 650 }
    const target = { x: 1200, y: 50 }
    const curvedControl = {
        x: origin.x + (target.x - origin.x) * 0.35,
        y: Math.min(origin.y, target.y) - 120,
    }

    // 1. L-shape trajectory (goes straight up to corner, then straight right)
    const lShapeSamples: DeliverySample[] = [
        { t: 0, progress: 0, x: 200, y: 650 },
        { t: 100, progress: 0.25, x: 200, y: 350 },
        { t: 200, progress: 0.5, x: 200, y: 50 },
        { t: 300, progress: 0.75, x: 700, y: 50 },
        { t: 400, progress: 1, x: 1200, y: 50 },
    ]
    expect(() =>
        assertBezierTrajectory(
            {
                origin,
                control: curvedControl,
                target,
                reducedMotion: false,
                samples: lShapeSamples,
                pulseSeen: true,
            },
            { expectedOrigin: origin, expectedTarget: target },
        ),
    ).toThrow(/Bezier curve/i)

    // 2. Single-point glitch on an otherwise straight line
    const glitchSamples: DeliverySample[] = [
        { t: 0, progress: 0, x: 200, y: 650 },
        { t: 100, progress: 0.25, x: 450, y: 500 },
        { t: 200, progress: 0.5, x: 550, y: 140 },
        { t: 300, progress: 0.75, x: 950, y: 200 },
        { t: 400, progress: 1, x: 1200, y: 50 },
    ]
    expect(() =>
        assertBezierTrajectory(
            {
                origin,
                control: curvedControl,
                target,
                reducedMotion: false,
                samples: glitchSamples,
                pulseSeen: true,
            },
            { expectedOrigin: origin, expectedTarget: target },
        ),
    ).toThrow(/Bezier curve/i)

    // 3. Decreasing timestamps t
    const backwardsTime = buildCurvedDelivery(origin, target, 8)
    backwardsTime.samples[3]!.t = backwardsTime.samples[2]!.t - 5
    expect(() =>
        assertBezierTrajectory(backwardsTime, {
            expectedOrigin: origin,
            expectedTarget: target,
        }),
    ).toThrow(/timestamp/i)

    // 4. Duplicate/stagnant progress
    const duplicateProgress = buildCurvedDelivery(origin, target, 8)
    duplicateProgress.samples[4]!.progress = duplicateProgress.samples[3]!.progress
    expect(() =>
        assertBezierTrajectory(duplicateProgress, {
            expectedOrigin: origin,
            expectedTarget: target,
        }),
    ).toThrow(/stagnant|duplicate/i)
})

test("supports short-distance (< 30px) curved Bezier and launchControlPoint vertical arcs while rejecting short straight lines", () => {
    const origin = { x: 500, y: 300 }
    const target = { x: 520, y: 300 }
    const modestControl = { x: 510, y: 290 }
    const modestSamples: DeliverySample[] = [0, 0.25, 0.5, 0.75, 1].map((p, i) => {
        const pt = evaluateQuadraticBezier(origin, modestControl, target, p)
        return { t: i * 16, progress: p, x: pt.x, y: pt.y }
    })
    assertBezierTrajectory(
        {
            origin,
            control: modestControl,
            target,
            reducedMotion: false,
            samples: modestSamples,
            pulseSeen: true,
        },
        { expectedOrigin: origin, expectedTarget: target },
    )

    // launchControlPoint-style vertical arc on short chord
    const verticalArc = buildCurvedDelivery(origin, target, 8)
    assertBezierTrajectory(verticalArc, {
        expectedOrigin: origin,
        expectedTarget: target,
    })

    // Short collinear straight line must still be rejected
    const shortStraightSamples: DeliverySample[] = [0, 0.25, 0.5, 0.75, 1].map((p, i) => ({
        t: i * 16,
        progress: p,
        x: origin.x + (target.x - origin.x) * p,
        y: origin.y,
    }))
    expect(() =>
        assertBezierTrajectory(
            {
                origin,
                control: { x: 510, y: 300 },
                target,
                reducedMotion: false,
                samples: shortStraightSamples,
                pulseSeen: true,
            },
            { expectedOrigin: origin, expectedTarget: target },
        ),
    ).toThrow(/collinear|deviation/i)
})

test("rapid consecutive delivery (Flight 1 -> immediate Flight 2 under reducedMotion) captures Flight 2's own origin", async ({
    page,
}) => {
    const html = `<!doctype html>
<html>
<head><meta charset="utf-8"></head>
<body>
  <button id="btn-1" type="button" style="position:fixed;left:120px;top:400px;width:60px;height:40px">B1</button>
  <button id="btn-2" type="button" style="position:fixed;left:420px;top:500px;width:60px;height:40px">B2</button>
  <button id="target-btn" type="button" style="position:fixed;left:1100px;top:20px;width:40px;height:32px">T</button>
  <div id="overlay" data-slot="nav-delivery-overlay"></div>
  <script>
    const overlay = document.getElementById("overlay");
    window.triggerFlight = (btnId, rm) => {
      const b = document.getElementById(btnId).getBoundingClientRect();
      const t = document.getElementById("target-btn").getBoundingClientRect();
      const origin = { x: b.left + b.width / 2, y: b.top + b.height / 2 };
      const target = { x: t.left + t.width / 2, y: t.top + t.height / 2 };
      const control = { x: origin.x + (target.x - origin.x) * 0.35, y: Math.min(origin.y, target.y) - 120 };
      overlay.setAttribute("data-last-delivery", JSON.stringify({ origin, control, target, reducedMotion: rm }));
      if (rm) {
        // Leave Flight 1 pulse intentionally in DOM to prove Flight 2 ignores stale pre-existing pulse!
        const pulse = document.createElement("span");
        pulse.setAttribute("data-slot", "nav-delivery-pulse");
        overlay.appendChild(pulse);
        return;
      }
      const pulse = document.createElement("span");
      pulse.setAttribute("data-slot", "nav-delivery-pulse");
      overlay.appendChild(pulse);
    };
  </script>
</body>
</html>`
    await page.setViewportSize({ width: 1280, height: 720 })
    await page.setContent(html)

    const origin1 = await centerOfLocator(page.locator("#btn-1"))
    const origin2 = await centerOfLocator(page.locator("#btn-2"))
    const target = await centerOfLocator(page.locator("#target-btn"))

    await page.emulateMedia({ reducedMotion: "reduce" })
    const flight1 = await recordNavDeliveryFlight(page, async () => {
        await page.evaluate(() => (window as unknown as { triggerFlight: (id: string, rm: boolean) => void }).triggerFlight("btn-1", true))
    })
    assertBezierTrajectory(flight1, {
        expectedOrigin: origin1,
        expectedTarget: target,
        expectReducedMotion: true,
    })

    // Immediately trigger Flight 2 while Flight 1's pulse & data-last-delivery are still in DOM
    const flight2 = await recordNavDeliveryFlight(page, async () => {
        await page.evaluate(() => (window as unknown as { triggerFlight: (id: string, rm: boolean) => void }).triggerFlight("btn-2", true))
    })
    assertBezierTrajectory(flight2, {
        expectedOrigin: origin2,
        expectedTarget: target,
        expectReducedMotion: true,
    })
})

test("handles synchronous star unmount on progress=1 tick while still rejecting early-stopped flights without arrival pulse", async ({
    page,
}) => {
    const html = `<!doctype html>
<html>
<head><meta charset="utf-8"></head>
<body>
  <div id="overlay" data-slot="nav-delivery-overlay"></div>
  <script>
    const overlay = document.getElementById("overlay");
    function quad(a, c, b, t) {
      const r = 1 - t;
      return r * r * a + 2 * r * t * c + t * t * b;
    }
    window.runSteppedFlight = (withPulse) => {
      overlay.innerHTML = "";
      const origin = { x: 200, y: 600 };
      const target = { x: 1100, y: 60 };
      const control = { x: 515, y: -60 };
      const star = document.createElement("span");
      star.id = "nav-delivery-active-star";
      star.setAttribute("data-slot", "nav-delivery-star");
      star.setAttribute("data-origin-x", String(origin.x));
      star.setAttribute("data-origin-y", String(origin.y));
      star.setAttribute("data-control-x", String(control.x));
      star.setAttribute("data-control-y", String(control.y));
      star.setAttribute("data-target-x", String(target.x));
      star.setAttribute("data-target-y", String(target.y));
      star.setAttribute("data-reduced-motion", "false");
      overlay.appendChild(star);

      // 8 discrete steps (0 .. 0.875), then on step 8 (=1.0) remove star synchronously without writing 1.0
      const steps = [0, 0.125, 0.25, 0.375, 0.5, 0.625, 0.75, 0.875];
      let idx = 0;
      function tick() {
        if (idx < steps.length) {
          const p = steps[idx++];
          const x = quad(origin.x, control.x, target.x, p);
          const y = quad(origin.y, control.y, target.y, p);
          star.setAttribute("data-progress", String(p));
          star.setAttribute("data-current-x", x.toFixed(2));
          star.setAttribute("data-current-y", y.toFixed(2));
          requestAnimationFrame(tick);
        } else {
          star.remove();
          if (withPulse) {
            const pulse = document.createElement("span");
            pulse.setAttribute("data-slot", "nav-delivery-pulse");
            overlay.appendChild(pulse);
          }
        }
      }
      requestAnimationFrame(tick);
    };
  </script>
</body>
</html>`
    await page.setViewportSize({ width: 1280, height: 720 })
    await page.setContent(html)

    // With arrival pulse: star unmounts on t=1 after 0.875, helper records completion cleanly
    const completed = await recordNavDeliveryFlight(page, async () => {
        await page.evaluate(() => (window as unknown as { runSteppedFlight: (p: boolean) => void }).runSteppedFlight(true))
    })
    expect(completed.pulseSeen).toBe(true)
    assertBezierTrajectory(completed, {
        expectedOrigin: { x: 200, y: 600 },
        expectedTarget: { x: 1100, y: 60 },
    })

    // Without arrival pulse (stopped at 0.875): must still fail monotonicity check!
    const aborted = await recordNavDeliveryFlight(page, async () => {
        await page.evaluate(() => (window as unknown as { runSteppedFlight: (p: boolean) => void }).runSteppedFlight(false))
    })
    expect(aborted.pulseSeen).toBe(false)
    expect(() =>
        assertBezierTrajectory(aborted, {
            expectedOrigin: { x: 200, y: 600 },
            expectedTarget: { x: 1100, y: 60 },
        }),
    ).toThrow(/monotonic/i)
})

test("coalesces <= 2px ease-out endpoint rounding jitter at progress=1 while still rejecting mid-flight stagnant progress", async ({
    page,
}) => {
    const html = `<!doctype html>
<html>
<head><meta charset="utf-8"><style>
#nav-delivery-active-star {
  position: fixed; width: 20px; height: 20px; transform: translate(-50%, -50%);
  pointer-events: none; background: gold; border-radius: 50%;
}
</style></head>
<body>
  <div id="overlay" data-slot="nav-delivery-overlay"></div>
  <script>
    const overlay = document.getElementById("overlay");
    function quad(a, c, b, t) {
      const r = 1 - t;
      return r * r * a + 2 * r * t * c + t * t * b;
    }
    window.runEndpointJitterFlight = () => {
      overlay.innerHTML = "";
      const origin = { x: 200, y: 600 };
      const target = { x: 1100, y: 60 };
      const control = { x: 515, y: -60 };
      const star = document.createElement("span");
      star.id = "nav-delivery-active-star";
      star.setAttribute("data-slot", "nav-delivery-star");
      star.setAttribute("data-origin-x", String(origin.x));
      star.setAttribute("data-origin-y", String(origin.y));
      star.setAttribute("data-control-x", String(control.x));
      star.setAttribute("data-control-y", String(control.y));
      star.setAttribute("data-target-x", String(target.x));
      star.setAttribute("data-target-y", String(target.y));
      star.setAttribute("data-reduced-motion", "false");
      overlay.appendChild(star);

      // raw=0.995 under ease-out (1 - (1 - raw)^2 = 0.999975) formats as "1.0000"
      // while x is ~0.03px short of target.x, followed by raw=1 ("1.0000" at target.x).
      const rawSteps = [0, 0.2, 0.4, 0.6, 0.8, 0.995, 1];
      let idx = 0;
      function tick() {
        const raw = rawSteps[idx++];
        const eased = 1 - Math.pow(1 - raw, 2);
        const x = quad(origin.x, control.x, target.x, eased);
        const y = quad(origin.y, control.y, target.y, eased);
        star.setAttribute("data-progress", eased.toFixed(4));
        star.setAttribute("data-current-x", x.toFixed(2));
        star.setAttribute("data-current-y", y.toFixed(2));
        star.style.left = x + "px";
        star.style.top = y + "px";
        if (idx < rawSteps.length) {
          requestAnimationFrame(tick);
        } else {
          requestAnimationFrame(() => {
            star.remove();
            const pulse = document.createElement("span");
            pulse.setAttribute("data-slot", "nav-delivery-pulse");
            overlay.appendChild(pulse);
          });
        }
      }
      requestAnimationFrame(tick);
    };

    window.runMidFlightStagnantFlight = () => {
      overlay.innerHTML = "";
      const origin = { x: 200, y: 600 };
      const target = { x: 1100, y: 60 };
      const control = { x: 515, y: -60 };
      const star = document.createElement("span");
      star.id = "nav-delivery-active-star";
      star.setAttribute("data-slot", "nav-delivery-star");
      star.setAttribute("data-origin-x", String(origin.x));
      star.setAttribute("data-origin-y", String(origin.y));
      star.setAttribute("data-control-x", String(control.x));
      star.setAttribute("data-control-y", String(control.y));
      star.setAttribute("data-target-x", String(target.x));
      star.setAttribute("data-target-y", String(target.y));
      star.setAttribute("data-reduced-motion", "false");
      overlay.appendChild(star);

      const frames = [
        { p: 0, posT: 0 },
        { p: 0.25, posT: 0.25 },
        { p: 0.5, posT: 0.5 },
        { p: 0.5, posT: 0.6 },
        { p: 0.75, posT: 0.75 },
        { p: 1, posT: 1 },
      ];
      let idx = 0;
      function tick() {
        if (idx < frames.length) {
          const f = frames[idx++];
          const x = quad(origin.x, control.x, target.x, f.posT);
          const y = quad(origin.y, control.y, target.y, f.posT);
          star.setAttribute("data-progress", String(f.p));
          star.setAttribute("data-current-x", x.toFixed(2));
          star.setAttribute("data-current-y", y.toFixed(2));
          star.style.left = x + "px";
          star.style.top = y + "px";
          requestAnimationFrame(tick);
        } else {
          star.remove();
          const pulse = document.createElement("span");
          pulse.setAttribute("data-slot", "nav-delivery-pulse");
          overlay.appendChild(pulse);
        }
      }
      requestAnimationFrame(tick);
    };
  </script>
</body>
</html>`
    await page.setViewportSize({ width: 1280, height: 720 })
    await page.setContent(html)

    const coalesced = await recordNavDeliveryFlight(page, async () => {
        await page.evaluate(() =>
            (
                window as unknown as { runEndpointJitterFlight: () => void }
            ).runEndpointJitterFlight(),
        )
    })
    expect(coalesced.pulseSeen).toBe(true)
    expect(coalesced.samples[coalesced.samples.length - 1]!.progress).toBe(1)
    assertBezierTrajectory(coalesced, {
        expectedOrigin: { x: 200, y: 600 },
        expectedTarget: { x: 1100, y: 60 },
    })

    const stagnant = await recordNavDeliveryFlight(page, async () => {
        await page.evaluate(() =>
            (
                window as unknown as { runMidFlightStagnantFlight: () => void }
            ).runMidFlightStagnantFlight(),
        )
    })
    expect(() =>
        assertBezierTrajectory(stagnant, {
            expectedOrigin: { x: 200, y: 600 },
            expectedTarget: { x: 1100, y: 60 },
        }),
    ).toThrow(/stagnant|duplicate/i)
})

test("does not synthesize arrival from t=0 data-last-delivery when early-aborted flight unmounts without pulse", async ({
    page,
}) => {
    const html = `<!doctype html>
<html>
<head><meta charset="utf-8"><style>
#nav-delivery-active-star {
  position: fixed; width: 20px; height: 20px; transform: translate(-50%, -50%);
  pointer-events: none; background: gold; border-radius: 50%;
}
</style></head>
<body>
  <div id="overlay" data-slot="nav-delivery-overlay"></div>
  <script>
    const overlay = document.getElementById("overlay");
    function quad(a, c, b, t) {
      const r = 1 - t;
      return r * r * a + 2 * r * t * c + t * t * b;
    }
    window.runEarlyAbortedFlightWithLastDelivery = () => {
      overlay.innerHTML = "";
      const origin = { x: 200, y: 600 };
      const target = { x: 1100, y: 60 };
      const control = { x: 515, y: -60 };
      overlay.setAttribute(
        "data-last-delivery",
        JSON.stringify({ origin, control, target, reducedMotion: false })
      );
      const star = document.createElement("span");
      star.id = "nav-delivery-active-star";
      star.setAttribute("data-slot", "nav-delivery-star");
      star.setAttribute("data-origin-x", String(origin.x));
      star.setAttribute("data-origin-y", String(origin.y));
      star.setAttribute("data-control-x", String(control.x));
      star.setAttribute("data-control-y", String(control.y));
      star.setAttribute("data-target-x", String(target.x));
      star.setAttribute("data-target-y", String(target.y));
      star.setAttribute("data-reduced-motion", "false");
      overlay.appendChild(star);

      const steps = [0, 0.2, 0.4, 0.6];
      let idx = 0;
      function tick() {
        if (idx < steps.length) {
          const p = steps[idx++];
          const x = quad(origin.x, control.x, target.x, p);
          const y = quad(origin.y, control.y, target.y, p);
          star.setAttribute("data-progress", String(p));
          star.setAttribute("data-current-x", x.toFixed(2));
          star.setAttribute("data-current-y", y.toFixed(2));
          star.style.left = x + "px";
          star.style.top = y + "px";
          requestAnimationFrame(tick);
        } else {
          star.remove();
        }
      }
      requestAnimationFrame(tick);
    };
  </script>
</body>
</html>`
    await page.setViewportSize({ width: 1280, height: 720 })
    await page.setContent(html)

    const aborted = await recordNavDeliveryFlight(page, async () => {
        await page.evaluate(() =>
            (
                window as unknown as {
                    runEarlyAbortedFlightWithLastDelivery: () => void
                }
            ).runEarlyAbortedFlightWithLastDelivery(),
        )
    })
    expect(aborted.pulseSeen).toBe(false)
    expect(aborted.samples.length).toBeGreaterThanOrEqual(1)
    expect(aborted.samples[aborted.samples.length - 1]!.progress).toBeLessThan(
        0.95,
    )
    expect(() =>
        assertBezierTrajectory(aborted, {
            expectedOrigin: { x: 200, y: 600 },
            expectedTarget: { x: 1100, y: 60 },
        }),
    ).toThrow(/monotonic/i)
})

test("assertBezierTrajectory rejects complete curved trajectory when pulseSeen is false for non-reduced-motion", () => {
    const origin = { x: 240, y: 720 }
    const target = { x: 1280, y: 36 }
    const captured = buildCurvedDelivery(origin, target)
    captured.pulseSeen = false
    expect(() =>
        assertBezierTrajectory(captured, {
            expectedOrigin: origin,
            expectedTarget: target,
        }),
    ).toThrow(/pulseSeen/i)
})
