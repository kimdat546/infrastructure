import { test, expect } from '@playwright/test';
import { mkdir } from 'node:fs/promises';

const directory = process.env.PREVIEW_DIR ?? 'test-results/preview';

test('render synthetic desktop and mobile previews, validate contrast and keyboard', async ({ page }) => {
  await mkdir(directory, { recursive: true });
  await page.setViewportSize({ width: 1280, height: 900 });
  await page.emulateMedia({ colorScheme: 'light', reducedMotion: 'reduce' });
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Infrastructure overview' })).toBeVisible();
  await page.keyboard.press('Tab');
  await expect(page.getByRole('link', { name: 'Skip to content' })).toBeFocused();
  await page.getByRole('combobox', { name: 'Theme' }).selectOption('light');
  await expect(page.locator('html')).toHaveAttribute('data-theme', 'light');
  for (const theme of ['light', 'dark']) {
    await page.getByRole('combobox', { name: 'Theme' }).selectOption(theme);
    await expect(page.locator('html')).toHaveAttribute('data-theme', theme);
    const ratios = await page.evaluate(() => {
      const styles = getComputedStyle(document.documentElement);
      const rgb = (s: string) => {
        const h = s.trim().replace('#', '');
        if (!/^[0-9a-f]{6}$/i.test(h)) throw new Error('Expected hex token');
        return [0, 2, 4].map(i => parseInt(h.slice(i, i + 2), 16) / 255);
      };
      const luminance = (s: string) => rgb(s).map(v => v <= .04045 ? v / 12.92 : ((v + .055) / 1.055) ** 2.4).reduce((sum, v, i) => sum + v * [.2126, .7152, .0722][i], 0);
      const ratio = (a: string, b: string) => {
        const x = luminance(a), y = luminance(b);
        return (Math.max(x, y) + .05) / (Math.min(x, y) + .05);
      };
      const val = (name: string) => styles.getPropertyValue(name);
      const output: number[] = [];
      for (const bg of ['--surface', '--canvas']) {
        for (const fg of ['--text', '--muted', '--good', '--warn']) output.push(ratio(val(fg), val(bg)));
      }
      output.push(ratio('#242720', val('--primary')));
      return output;
    });
    expect(Math.min(...ratios)).toBeGreaterThanOrEqual(4.5);
    console.log('CONTRAST', theme, Math.min(...ratios).toFixed(2));
    await page.getByRole('heading', { name: 'Infrastructure overview' }).click();
    if (theme === 'light') await page.screenshot({ path: directory + '/overview-light.jpg', type: 'jpeg', quality: 62, animations: 'disabled' });
  }
  await page.getByRole('link', { name: 'View FinOps' }).click();
  await expect(page.getByRole('heading', { name: 'FinOps', exact: true })).toBeVisible();
  await page.getByRole('button', { name: /Metric/ }).click();
  await expect(page.getByRole('columnheader', { name: /Metric/ })).toHaveAttribute('aria-sort', 'ascending');
  await page.getByRole('button', { name: /Metric/ }).click();
  await expect(page.getByRole('columnheader', { name: /Metric/ })).toHaveAttribute('aria-sort', 'descending');
  await page.getByRole('heading', { name: 'FinOps', exact: true }).click();
  await page.screenshot({ path: directory + '/finops-dark.jpg', type: 'jpeg', quality: 62, animations: 'disabled' });
  await page.getByRole('button', { name: 'Find page' }).focus();
  await page.keyboard.press('Control+k');
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.keyboard.press('Escape');
  await expect(page.getByRole('dialog')).toBeHidden();
  await expect(page.getByRole('button', { name: 'Find page' })).toBeFocused();
  await page.setViewportSize({ width: 390, height: 844 });
  await page.getByRole('combobox', { name: 'Theme' }).selectOption('light');
  await page.getByRole('heading', { name: 'FinOps', exact: true }).click();
  expect(await page.evaluate(() => document.documentElement.scrollWidth <= innerWidth)).toBe(true);
  await page.screenshot({ path: directory + '/finops-mobile.jpg', type: 'jpeg', quality: 62, animations: 'disabled', fullPage: true });
});
