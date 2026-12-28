import "@testing-library/jest-dom/vitest";
import { configure } from "@testing-library/react";

// findBy and waitFor give up after 1 s, too few when a screen opens and then
// waits for typing to stop while GitHub's Windows runner is busy. They still
// return as soon as they succeed.
configure({ asyncUtilTimeout: 5000 });
