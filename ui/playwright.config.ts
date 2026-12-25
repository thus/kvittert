import { defineConfig, devices } from '@playwright/test'

const chromium = { ...devices['Desktop Chrome'], viewport: { width: 1440, height: 900 } }

// Against the stack of compose.test.yaml.
export default defineConfig({
  testDir: 'e2e',
  globalSetup: './e2e/forward.ts',
  fullyParallel: true,
  workers: 4,
  forbidOnly: Boolean(process.env.CI),
  retries: 0,
  // For a machine busy with other work: axe takes much of it. What hangs is found by actionTimeout.
  timeout: 120_000,
  reporter: 'list',
  use: {
    baseURL: process.env.KVITTERT_URL ?? 'http://kvittert-test.localhost:8391',
    // What is not there by now does not come: not to wait for the whole test to time out.
    actionTimeout: 10_000,
    trace: 'retain-on-failure',
    locale: 'nb-NO',
    timezoneId: 'Europe/Oslo',
  },
  projects: [
    // In this order, as the first makes the organization that the others are of.
    { name: 'set-up', testMatch: 'set-up.spec.ts', use: chromium },
    {
      name: 'accounts',
      testIgnore: 'set-up.spec.ts',
      dependencies: ['set-up'],
      // Left by set-up.spec.ts.
      use: { ...chromium, storageState: 'test-results/ada.json' },
    },
  ],
})
