import {test,expect} from '@playwright/test';
test('desktop navigation, filter, theme and command palette',async({page})=>{
  await page.goto('/');
  await expect(page.getByRole('heading',{name:'Infrastructure overview'})).toBeVisible();
  await expect(page.getByRole('button',{name:'Run build'})).toBeDisabled();
  await page.getByRole('link',{name:'View FinOps'}).click();
  await expect(page.getByRole('heading',{name:'FinOps',exact:true})).toBeVisible();
  await page.getByRole('searchbox').fill('credit');
  await expect(page.getByRole('row',{name:/GitHub remaining credit/})).toBeVisible();
  await expect(page.getByRole('row',{name:/Actual invoice/})).toHaveCount(0);
  await page.getByRole('searchbox').fill('nothing matches');
  await expect(page.getByText('No matching metrics.')).toBeVisible();
  await page.getByRole('combobox',{name:'Theme'}).selectOption('dark');
  await expect(page.locator('html')).toHaveAttribute('data-theme','dark');
  await page.keyboard.press('Control+k');
  await expect(page.getByRole('dialog')).toBeVisible();
  await page.getByRole('button',{name:'Overview',exact:true}).click();
  await expect(page.getByRole('heading',{name:'Infrastructure overview'})).toBeVisible();
});
test('mobile has no page overflow and collapsible navigation',async({page})=>{
  await page.setViewportSize({width:390,height:844});
  await page.goto('/');
  await expect(page.getByRole('heading',{name:'Infrastructure overview'})).toBeVisible();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
  await page.getByRole('button',{name:'Collapse navigation'}).click();
  await expect(page.getByRole('navigation')).toBeHidden();
  await page.getByRole('button',{name:'Expand navigation'}).click();
  await page.getByRole('link',{name:'FinOps',exact:true}).click();
  await expect(page.getByRole('heading',{name:'FinOps',exact:true})).toBeVisible();
  expect(await page.evaluate(()=>document.documentElement.scrollWidth<=window.innerWidth)).toBe(true);
});

test('all eight read-only sections are reachable and narrow layouts stay bounded', async ({page})=>{
  await page.setViewportSize({width:390,height:844});
  const sections=[
    ['Compute','Dispatch job'],['Machines','Connect machine'],['Projects','Deploy project'],
    ['Network','Change network'],['Activity','Connect event stream'],['Policies','Change policy']
  ];
  await page.goto('/');
  for(const [name,action] of sections){
    await page.getByRole('navigation').getByRole('link',{name,exact:true}).click();
    await expect(page.getByRole('heading',{name,exact:true})).toBeVisible();
    await expect(page.getByRole('button',{name:action,exact:true})).toBeDisabled();
    await expect(page.getByText('Not live telemetry',{exact:false})).toBeVisible();
    await expect(page.getByRole('navigation').getByRole('link',{name,exact:true})).toHaveAttribute('aria-current','page');
    expect(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth)).toBe(true);
    await page.getByRole('searchbox').fill('no match expected');
    await expect(page.getByText('No matching metrics.')).toBeVisible();
  }
  await page.getByRole('button',{name:'Find page'}).click();
  await page.getByPlaceholder('Find a workspace page').fill('compute');
  await page.getByRole('dialog').getByRole('button',{name:'Compute',exact:true}).click();
  await expect(page.getByRole('heading',{name:'Compute',exact:true})).toBeVisible();
});
