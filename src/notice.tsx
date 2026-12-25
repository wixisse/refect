import { createMotion, Easing, signal, Text, View } from "nsh";
import { Button } from "ely/ui";
import { DottedLoader } from "./pixel";

export interface Notice {
  id: number;
  text: string;
  action?: { label: string; run: () => void };
}

export const notice = signal<Notice | null>(null);

let timer: ReturnType<typeof setTimeout> | undefined;
let next = 0;

/** Shows a small notice under the equalizer, with an optional action. */
export function showNotice(text: string, action?: { label: string; run: () => void }, ms = 4000) {
  if (timer) clearTimeout(timer);
  const id = ++next;
  notice.set({ id, text, action });
  timer = setTimeout(() => {
    if (notice()?.id === id) notice.set(null);
  }, ms);
}

export function dismissNotice() {
  if (timer) clearTimeout(timer);
  timer = undefined;
  notice.set(null);
}

function NoticeCard(props: { now: Notice }) {
  const motion = createMotion({ enter: { keyframes: { opacity: [0, 1], translateY: [8, 0] }, duration: 160, easing: Easing.out(Easing.cubic) } });
  const now = props.now;
  return (
    <View role="status" accessibilityLabel={now.text} class="flex-row items-center gap-3 rounded-lg border border-foreground bg-popover px-4 py-2 shadow-lg" style={{ ...motion.style, pointerEvents: "auto" }}>
      <DottedLoader count={3} class="text-accent" />
      <Text class="text-[13px] text-foreground">{now.text}</Text>
      {now.action && (
        <Button
          label={now.action.label}
          variant="link"
          size="small"
          onPress={() => {
            const id = now.id;
            now.action!.run();
            if (notice()?.id === id) dismissNotice();
          }}
        />
      )}
      <View role="button" accessibilityLabel="Dismiss" class="size-6 items-center justify-center rounded-md text-muted-foreground hover:bg-muted hover:text-foreground" onPress={dismissNotice}>
        <Text class="text-xs">×</Text>
      </View>
    </View>
  );
}

/** The notice in the window's look; rises over the equalizer's bottom edge. */
export function NoticeHost() {
  return (
    <View class="absolute inset-x-0 bottom-8 items-center" style={{ pointerEvents: "box-none" }}>
      {[notice()].map((now) => (now ? <NoticeCard now={now} /> : null))}
    </View>
  );
}
