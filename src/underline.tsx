import { View } from "nsh";

/** A hairline under a heading whose accent fill slides in from the left. */
export function Underline(props: { active?: boolean; hover?: boolean; class?: string }) {
  const fill = props.hover ? "scale-x-0 group-hover:scale-x-100" : props.active ? "scale-x-100" : "scale-x-0";
  return (
    <View class={`relative h-[2px] w-full bg-border ${props.class ?? ""}`}>
      <View class={`absolute inset-y-0 left-0 w-full origin-left bg-accent transition duration-200 ease-out ${fill}`} />
    </View>
  );
}
