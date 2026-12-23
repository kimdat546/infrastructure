// No fixture injection in the release entry.
import assets from './assets.js';
import {readApi,readMonthly,supplemental} from './worker-data';
import {createDashboardWorker} from './worker-http';

export default createDashboardWorker({readApi,readMonthly,supplemental,assets});
