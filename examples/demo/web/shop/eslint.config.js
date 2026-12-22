// A few of ESLint's own rules: src/ breaks some on purpose, so the Lint view (I) has findings to show.
export default [
  {
    files: ["src/**/*.js"],
    rules: {
      eqeqeq: "error",
      "no-console": "warn",
      "no-unused-vars": "error",
      "no-var": "error",
      "prefer-const": "error",
    },
  },
];
