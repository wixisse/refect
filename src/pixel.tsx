import { Animated, cleanup, createAnimatedValue, Easing, effect, reduceMotion, View } from "nsh";

/** A row of pixel dots chasing each other, still when motion is reduced. */
export function DottedLoader(props: { count?: number; class?: string }) {
  const count = props.count ?? 4;
  const dots = Array.from({ length: count }, (_, i) => createAnimatedValue(i === 0 ? 1 : 0.2));
  effect(() => {
    if (reduceMotion()) return;
    const loops = dots.map((dot, i) =>
      Animated.loop(
        Animated.sequence([
          Animated.delay(i * 110),
          Animated.timing(dot, { toValue: 1, duration: 180, easing: Easing.out(Easing.quad) }),
          Animated.timing(dot, { toValue: 0.2, duration: 260, easing: Easing.in(Easing.quad) }),
          Animated.delay((count - 1 - i) * 110),
          Animated.timing(dot, { toValue: i === 0 ? 1 : 0.2, duration: 1 }),
        ]),
      ),
    );
    loops.forEach((loop) => loop.start());
    cleanup(() => loops.forEach((loop) => loop.stop()));
  });
  return (
    <View class={`flex-row items-center gap-1 ${props.class ?? ""}`}>
      {dots.map((dot) => <View class="size-[4px] bg-current" style={{ opacity: dot }} />)}
    </View>
  );
}

/** A quiet breathing marker for the active preset, still when motion is reduced. */
export function BreathingBar(props: { class?: string }) {
  const opacity = createAnimatedValue(0.85);
  effect(() => {
    if (reduceMotion()) return;
    const loop = Animated.loop(
      Animated.sequence([
        Animated.timing(opacity, { toValue: 1, duration: 1400, easing: Easing.inOut(Easing.quad) }),
        Animated.timing(opacity, { toValue: 0.65, duration: 1400, easing: Easing.inOut(Easing.quad) }),
      ]),
    );
    loop.start();
    cleanup(() => loop.stop());
  });
  return <View class={props.class} style={{ opacity }} />;
}
