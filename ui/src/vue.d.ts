// For tools that read TypeScript without Vue's language tools (ESLint's
// type information); vue-tsc reads the components themselves.
declare module '*.vue' {
  import type { DefineComponent } from 'vue'
  const component: DefineComponent
  export default component
}
