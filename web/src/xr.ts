/** The way into VR: whether a headset is there, and opening it. The view itself is `vr.ts`. */

import { useEffect, useState } from "preact/hooks";
import { palaceStage, toast } from "./engine";
import type { Stage3D } from "./stage3d";

/** Whether this browser can show VR now (a headset's own browser, or one plugged in). */
export function useHeadset(): boolean {
  const [there, setThere] = useState(false);
  useEffect(() => {
    const xr = navigator.xr;
    if (!xr) return;
    let gone = false;
    const look = () =>
      void xr.isSessionSupported("immersive-vr").then(
        (yes) => !gone && setThere(yes),
        () => !gone && setThere(false),
      );
    look();
    xr.addEventListener("devicechange", look);
    return () => {
      gone = true;
      xr.removeEventListener("devicechange", look);
    };
  }, []);
  return there;
}

/** Asks for the headset first: browsers allow that only straight after a press. */
async function open(show: (session: XRSession) => Promise<void>) {
  let session: XRSession | undefined;
  try {
    session = await navigator.xr!.requestSession("immersive-vr", {
      requiredFeatures: ["local-floor"],
      optionalFeatures: ["hand-tracking", "layers"],
    });
    await show(session);
  } catch (e) {
    console.error(e);
    void session?.end().catch(() => {});
    toast("VR didn't start. Put the headset on, close anything else using it, and try again.", true);
  }
}

/** Walks the memory palace at life size, starting outside `house` or at the first one. */
export const palaceVr = (house: number | null) =>
  open(async (session) => {
    const [{ Stage3D }, { walkPalace }] = await Promise.all([import("./stage3d"), import("./vr")]);
    const stage = new Stage3D(document.createElement("div"), palaceStage());
    try {
      await walkPalace(session, stage, house ?? 0);
    } finally {
      stage.close();
    }
  });

/** Puts a model in the room, to walk round, pick up and run. */
export const modelVr = (stage: Stage3D) =>
  open(async (session) => {
    const { holdModel } = await import("./vr");
    await holdModel(session, stage);
  });
