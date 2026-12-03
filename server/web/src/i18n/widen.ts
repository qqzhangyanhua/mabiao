/** 把字面量收成同结构的可赋值类型，用来在编译期对齐另一种语言。 */
export type Widen<T> = T extends (...args: infer A) => infer R
  ? (...args: A) => Widen<R>
  : T extends string
    ? string
    : T extends number
      ? number
      : T extends boolean
        ? boolean
        : { [K in keyof T]: Widen<T[K]> };
