# data — pipelines, analytics, notebooks and model training

## Boss
- Say in the brief what data the worker may read, and that source data is never changed in place.
- Give a small sample or tell the worker to make one: a slice should be checkable in minutes, not in a full run.
- A long or paid run (training, a backfill, a large query) is the user's decision: ask before it starts.
- Cut by stage (load, clean, transform, model, report), with the shape of the data between stages fixed first.
- Ask for numbers in the report: rows in and out, the metric before and after.

## Worker
- Make runs repeatable: fixed seeds, pinned versions, no dependence on today's date or on row order.
- Check the data at the borders of your step: schema, row counts, nulls, duplicates, value ranges. Fail loudly on a surprise.
- A step run twice should give the same result and not double the rows.
- Compare with a baseline before calling something better; one run on one seed proves little.
- Watch for leakage: information from the test period or from the target reaching the features.
- Logic lives in modules with tests; notebooks are for looking. Clear notebook outputs that hold data before committing.
- Never commit data, credentials or personal information; write outputs where the project says.
- Report what you ran on a sample and what has not been run in full.

## Reviewer
- Joins that multiply or drop rows, wrong keys, time zones, a date range that is off by one.
- Train and test really separate; metrics computed on the right split.
- Reproduce the headline number on the sample if you can.
- Bad rows handled silently (dropped, filled) should be counted and reported, not hidden.
- Cost: a query or a job that scans far more than it needs.
