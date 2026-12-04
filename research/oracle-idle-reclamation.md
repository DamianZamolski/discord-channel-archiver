# Oracle idle reclamation of the archiver's VM

Research for [#19](https://github.com/DamianZamolski/discord-channel-archiver/issues/19). Terms follow [`GLOSSARY.md`](../GLOSSARY.md).

**Question.** Can Oracle's reclamation of idle Always Free compute instances take away the archiver's VM (`VM.Standard.E2.1.Micro`, x86_64, Ubuntu, 1 GB RAM)? If so, what is the cheapest way to keep the VM within Oracle's terms?

**Why it matters.** The VM holds the only copy of the Archive records: a local JSON file, the Archive record store. If the VM is terminated, archived channels can no longer be restored to their Origin categories. [#16](https://github.com/DamianZamolski/discord-channel-archiver/issues/16) decided against a heartbeat, so nothing in the archiver would report a reclaimed VM.

## Sources

Every claim below cites one of these. All pages were read on 2026-12-03.

- Oracle documentation on docs.oracle.com:
  - [Always Free Resources](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm) (current), and Wayback Machine snapshots of the same page from [2022-11-17](https://web.archive.org/web/20221117050750/https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm), [2023-02-10](https://web.archive.org/web/20230210015314/https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm) and [2023-12-02](https://web.archive.org/web/20231202033314/https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm).
  - [Oracle Cloud Infrastructure Free Tier](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier.htm) and [What Happens When the Promotion Expires](https://docs.oracle.com/en-us/iaas/Content/GSG/Tasks/signingup_topic-What_Happens_When_the_Promotion_Expires.htm).
  - [Managing Account Upgrades and Payment Method](https://docs.oracle.com/en-us/iaas/Content/Billing/Tasks/changingpaymentmethod.htm) and [Budgets](https://docs.oracle.com/en-us/iaas/Content/Billing/Concepts/budgetsoverview.htm).
  - Compute and Block Volume: [Boot Volumes](https://docs.oracle.com/en-us/iaas/Content/Block/Concepts/bootvolumes.htm), [Terminating an Instance](https://docs.oracle.com/en-us/iaas/Content/Compute/Tasks/terminatinginstance.htm), [Resource Billing for Stopped Instances](https://docs.oracle.com/en-us/iaas/Content/Compute/Tasks/resource-billing-stopped-instances.htm) and [Resolving Out of Host Capacity error](https://docs.oracle.com/en-us/iaas/Content/Compute/Tasks/troubleshooting-out-of-host-capacity.htm).
  - Announcements: [Email Delivery](https://docs.oracle.com/en-us/iaas/Content/General/Concepts/announcements_topic-Email_Delivery.htm).
- Oracle's [Cloud Free Tier FAQ](https://www.oracle.com/cloud/free/faq/) on oracle.com.
- Oracle contracts:
  - [Oracle PaaS and IaaS Universal Credits Service Descriptions](https://www.oracle.com/contracts/docs/paas_iaas_universal_credits_3940775.pdf), version "Oracle UCM v110526", effective 05-November-2026. The relevant part is section E, "Always Free Cloud Services", on pages 29-30.
  - [Oracle Cloud Services Agreement](https://www.oracle.com/contracts/docs/cloud_csa_online_v062223_us_eng.pdf) (CSA), version v062223 US, the version the Free Tier FAQ links.
- OCI CLI and SDK, used to read the account type: [`oci osp-gateway subscription-service subscription list`](https://docs.oracle.com/en-us/iaas/tools/oci-cli/latest/oci_cli_docs/cmdref/osp-gateway/subscription-service/subscription/list.html), and the `Subscription` model in [oracle/oci-python-sdk at `a11eca3`](https://github.com/oracle/oci-python-sdk/blob/a11eca3fdd8ba13a77a2996f0f56051ae404472c/src/oci/osp_gateway/models/subscription.py#L18-L64).
- **Secondary evidence only**, never the only source for a claim:
  - [51sec.org, 2023-05-16](https://www.51sec.org/2023/05/16/oracle-cloud-cleaning-up-idle-compute-instances-how-to-keep-it/), which reproduces a January 2023 Oracle notice email from Reddit.
  - [InfoQ, 2026-07-03](https://www.infoq.com/news/2026/07/oracle-cloud-free-tier-limits/), on an unannounced cut to the Always Free A1 allowance.

Oracle's community forums (community.oracle.com, forums.oracle.com) refused automated reads (HTTP 403), so no forum thread was used. Nothing was started, stopped or upgraded; the only account access was one read-only `oci` list call (point 1).

## Short answers

| # | Question | Answer |
|---|----------|--------|
| 1 | Account type | **Free Tier**, not upgraded. The 30-day Free Trial is over |
| 2 | Does idle reclamation apply? | Yes. The archiver's VM meets the idle criteria, and the account is the type the rule was first written for |
| 3 | Does Pay As You Go remove it? | Probably. Oracle's 2022 docs said "Unpaid Free Tier accounts only", the current contract's termination clause covers only customers who "only order Always Free Cloud Services", and Oracle's 2023 notice email offered PAYG as the way out. The current docs no longer say who is affected |
| 4 | Stop or terminate? | Not documented today. In 2022 the docs said reclaiming "includes actions such as stopping or terminating", and that a reclaimed instance "will appear as stopped" and can be started again. A stopped instance keeps its boot volume |
| 5 | Warning? | Not promised by the current docs. The 2022 docs said "without notice". Oracle's 2023 email gave one week. The contract allows ending a free-only customer's Always Free service, or the whole account, "upon 7 days' notice", sent by email to the address on record |
| 6 | Cheapest way to keep the VM within the terms | Upgrade to Pay As You Go: $0 a month while usage stays within Always Free, plus a temporary $100 card authorization at upgrade. The upgrade cannot be undone, and anything beyond Always Free is billed |
| 7 | Artificial load | No term found that forbids a CPU load generator. No Oracle source endorses it either, and it does not guarantee anything: "may be reclaimed" is at Oracle's discretion and the thresholds have changed before |

## 1. The account type

**How it was read.** The OSP Gateway `ListSubscriptions` call is a read-only list of the tenancy's subscription plan ([CLI reference](https://docs.oracle.com/en-us/iaas/tools/oci-cli/latest/oci_cli_docs/cmdref/osp-gateway/subscription-service/subscription/list.html)):

```sh
oci osp-gateway subscription-service subscription list \
  --compartment-id <tenancy OCID> --osp-home-region <home region name>
```

The returned `Subscription` has `plan-type`, which is `FREE_TIER` or `PAYG`, and `upgrade-state`, which is `PROMO`, `SUBMITTED`, `ERROR` or `UPGRADED` (SDK model: [constants L18-L41](https://github.com/oracle/oci-python-sdk/blob/a11eca3fdd8ba13a77a2996f0f56051ae404472c/src/oci/osp_gateway/models/subscription.py#L18-L41), [`plan_type` L288-L300](https://github.com/oracle/oci-python-sdk/blob/a11eca3fdd8ba13a77a2996f0f56051ae404472c/src/oci/osp_gateway/models/subscription.py#L288-L300), [`upgrade_state` L558-L570](https://github.com/oracle/oci-python-sdk/blob/a11eca3fdd8ba13a77a2996f0f56051ae404472c/src/oci/osp_gateway/models/subscription.py#L558-L570)). These values match the Console: its Upgrade page shows "Plan Type (Free Tier)", and after an upgrade "the Plan Type field changes from Free Tier to Pay As You Go" ([Managing Account Upgrades](https://docs.oracle.com/en-us/iaas/Content/Billing/Tasks/changingpaymentmethod.htm)).

**Result on 2026-12-03.** `plan-type` is `FREE_TIER` and `upgrade-state` is `PROMO`, so no upgrade has been submitted. The subscription started more than 30 days ago, so the standard 30-day Free Trial is over ([Free Tier](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier.htm): "$300 of cloud credits that are valid for up to 30 days"). In the words of the contract, the account "only order[s] Always Free Cloud Services" (point 2).

## 2. Who idle reclamation applies to

**The rule today.** Under "Idle Compute Instances" ([Always Free Resources](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm)):

> Idle Always Free compute instances may be reclaimed by Oracle. Oracle will deem virtual machine and bare metal compute instances as idle if, during a 7-day period, the following are true:
> - CPU utilization for the 95th percentile is less than 20%
> - Network utilization is less than 20%
> - Memory utilization is less than 20% (applies to A1 shapes only)

The current text names no account type. The same page opens with "All Oracle Cloud Infrastructure accounts (whether free or paid) have a set of resources that are free of charge", so paid accounts have "Always Free compute instances" too.

**The thresholds have moved.** The page said "less than 10%" on [2023-02-10](https://web.archive.org/web/20230210015314/https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm) and "less than 20%" by [2023-12-02](https://web.archive.org/web/20231202033314/https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm). A secondary source also reports a 15% step in April 2023 ([51sec.org](https://www.51sec.org/2023/05/16/oracle-cloud-cleaning-up-idle-compute-instances-how-to-keep-it/)).

**Applied to the archiver.** An hourly one-shot run leaves CPU and network near zero for almost all of every 7-day window, so the VM meets both E2 criteria. The memory criterion does not apply to `VM.Standard.E2.1.Micro`.

**Evidence that Pay As You Go is exempt:**

1. **Oracle's docs in 2022.** The [2022-11-17 snapshot](https://web.archive.org/web/20221117050750/https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm) carried a warning at the top of the page: "Unpaid Free Tier accounts only. Idle Always Free resources for unpaid Free Tier accounts can be reclaimed at any time, without notice. Reclaiming includes actions such as stopping or terminating." This warning is gone from the current page, and no replacement names an account type.
2. **The current contract.** [Universal Credits Service Descriptions](https://www.oracle.com/contracts/docs/paas_iaas_universal_credits_3940775.pdf), section E, p. 29: "If You only order Always Free Cloud Services, Oracle may end, upon 7 days' notice: (i) Your right to use an applicable Always Free Cloud Service(s), or (ii) the Oracle Cloud Services Account, if You have not used the Always Free Cloud Services or have no activity during the 7 day period preceding the date of the Notice". The condition "only order Always Free Cloud Services" is the line between a Free Tier account and a paying one. This is the contractual basis that matches the 7-day window. The contract does not call it "idle reclamation", so treating the two as the same mechanism is an inference.
3. **Oracle's notice email in 2023 (secondary).** As reproduced by [51sec.org](https://www.51sec.org/2023/05/16/oracle-cloud-cleaning-up-idle-compute-instances-how-to-keep-it/): "Oracle Cloud Infrastructure (OCI) will be reclaiming idle Always Free compute resources from Always Free customers. [...] You can keep idle compute instances from being stopped by converting your account to Pay As You Go (PAYG). With PAYG, you will not be charged as long as your usage for all OCI resources remains within the Always Free limits."

**Conclusion.** The rule applies to this account. Every Oracle statement that names an account type limits the rule to free-only or unpaid accounts. No current Oracle page, however, says in so many words that PAYG instances are never reclaimed.

## 3. What reclaiming does

**Stop or terminate.** The current docs say only "may be reclaimed". The [2022-11-17 docs](https://web.archive.org/web/20221117050750/https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm) were more specific:

- At the top of the page: "Reclaiming includes actions such as stopping or terminating."
- Under "Idle Compute Instances": "Idle Always Free compute instances may be reclaimed without notice. If this happens to your Always Free compute instance, it will appear as stopped in the Console. To restart the instance: [...] Click the Always Free compute instance. Click Start."

The 2023 notice email (secondary) also said "These idle instances will be stopped one week from today". The contract clause in point 2 goes further: it lets Oracle end "Your right to use an applicable Always Free Cloud Service(s)" or the whole account, which is more than a stop.

**Boot volume of a stopped instance.** It is kept. A boot volume "is associated with that instance until you terminate the instance", and you "can stop the instance and detach the boot volume" ([Boot Volumes](https://docs.oracle.com/en-us/iaas/Content/Block/Concepts/bootvolumes.htm)). For standard shapes, "Stopping an instance pauses billing. However, stopped instances continue to count toward your service limits" ([Resource Billing for Stopped Instances](https://docs.oracle.com/en-us/iaas/Content/Compute/Tasks/resource-billing-stopped-instances.htm)). So a stop leaves the Archive record store intact on disk.

**Boot volume of a terminated instance.** When a user terminates an instance, the boot volume is preserved by default unless "Permanently delete the attached boot volume" is selected ([Terminating an Instance](https://docs.oracle.com/en-us/iaas/Content/Compute/Tasks/terminatinginstance.htm)). Oracle does not document what its own reclamation does with the boot volume. Its other reclamation, of paid resources after a Free Trial, deletes them for good: "reclaimed resources can't be recovered—they are permanently deleted" ([FAQ](https://www.oracle.com/cloud/free/faq/)).

**Starting again.** A stopped instance can be started again from the Console ([2022 docs](https://web.archive.org/web/20221117050750/https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm)). The 2023 email (secondary) added a condition: "you can restart it as long as the associated compute shape is available in your region". Oracle's capacity troubleshooting covers both cases: "When you start or create a VM, don't specify a Fault Domain" ([Out of Host Capacity](https://docs.oracle.com/en-us/iaas/Content/Compute/Tasks/troubleshooting-out-of-host-capacity.htm)). So a start can fail for a while when the E2.1.Micro pool is full.

**Warning: whether, how and when.**

- Current docs: no promise of a warning.
- 2022 docs: "without notice".
- 2023 email (secondary): sent about one week before the stop.
- Contract: for free-only customers, "upon 7 days' notice" ([Service Descriptions](https://www.oracle.com/contracts/docs/paas_iaas_universal_credits_3940775.pdf), p. 29). The CSA §16.2 says notices specific to a customer go "by electronic mail to Your e-mail address on record in our account information", or by post ([CSA](https://www.oracle.com/contracts/docs/cloud_csa_online_v062223_us_eng.pdf), p. 7).
- Separately, OCI service status announcements go "to the default tenancy administrator email address on record". Oracle itself calls email "inherently unreliable" and recommends checking the Console, API or CLI instead ([Email Delivery](https://docs.oracle.com/en-us/iaas/Content/General/Concepts/announcements_topic-Email_Delivery.htm)). Whether idle-reclamation notices go out as such announcements is not documented.

## 4. Options to keep the VM

| Option | Cost | Within Oracle's terms? | What it does not cover |
|---|---|---|---|
| **A. Upgrade to Pay As You Go** | $0 a month inside Always Free limits. A $100 (or local equivalent) card authorization at upgrade | Yes: Oracle's own suggested route | Current docs do not state the exemption (point 2). Anything beyond Always Free is billed. Cannot be undone |
| **B. Generate artificial load** | $0, but it uses the VM's small CPU and 1 GB RAM next to the archiver | Not forbidden by any term found. Not endorsed either | Oracle's measurement and thresholds are not published and have changed. Oracle may still treat the VM as idle, or the load as "unusual activity" |
| **C. Accept a stop and start the VM again** | $0 | Yes | Needs someone to notice the stop, which #16 ruled out on the archiver side. Does not help if Oracle terminates instead of stopping |

### A. Upgrade to Pay As You Go

- **Ongoing cost.** "Oracle doesn't charge for Always Free resources after you upgrade, and will only charge you for resource usage above the Always Free limits" ([Always Free Resources](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm)). Also "You will only be charged for services that you use that exceeds Always Free", with "No minimums and no prepayment" ([FAQ](https://www.oracle.com/cloud/free/faq/)).
- **Card hold.** "When upgrading your free account, however, your credit card is authorized for $100 USD (or its equivalent in your country) at the time of the upgrade. [...] the credit card authorizations are immediately reversed on the Oracle side. The vendor/banking institution at your location, however, decides how long it takes for the reversal to be processed." ([Managing Account Upgrades](https://docs.oracle.com/en-us/iaas/Content/Billing/Tasks/changingpaymentmethod.htm)). Separately, "Oracle may periodically check the validity of your card, resulting in a temporary 'authorization' hold", which does "not result in actual charges" ([FAQ](https://www.oracle.com/cloud/free/faq/)).
- **Process.** Billing & Cost Management, then Upgrade and Manage Payment. The account is Individual by default. "The upgrade can take a day or two to complete", and a confirmation email follows ([Managing Account Upgrades](https://docs.oracle.com/en-us/iaas/Content/Billing/Tasks/changingpaymentmethod.htm)).
- **Risks of charges.**
  - "There is no option to downgrade your account" ([FAQ](https://www.oracle.com/cloud/free/faq/)).
  - Any resource beyond the Always Free allowance is billed. Examples: a third micro instance, more than 200 GB of block storage including boot volumes, more than five volume backups, or a shape or image that is not Always Free-eligible ([Always Free Resources](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm)).
  - Budgets are only "soft limits": they send alert emails and are evaluated every 24 hours ([Budgets](https://docs.oracle.com/en-us/iaas/Content/Billing/Concepts/budgetsoverview.htm)). Oracle points to compartment quotas "to control resource consumption" ([Always Free Resources](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm)).
  - Oracle "in its sole discretion may remove or modify an Always Free Cloud Service [...] at any time". A customer using it "may switch to a subscription fee-based version of the Removed Service" ([Service Descriptions](https://www.oracle.com/contracts/docs/paas_iaas_universal_credits_3940775.pdf), p. 30). How such a change would be applied to a running PAYG instance is not documented.
  - A paid account can be suspended if "Your digital payment method is refused" ([CSA §9.3](https://www.oracle.com/contracts/docs/cloud_csa_online_v062223_us_eng.pdf), p. 4). The card on file must stay valid.
- **Side benefit.** A PAYG account gets "access to customer support to open tickets" ([FAQ](https://www.oracle.com/cloud/free/faq/)). Customers using only Always Free resources are not eligible for Oracle Support. Always Free services themselves still have no SLA ([Service Descriptions](https://www.oracle.com/contracts/docs/paas_iaas_universal_credits_3940775.pdf), p. 29).

### B. Artificially generated load

- **What the terms say.**
  - The CSA's Acceptable Use Policy, §1.3 ([CSA](https://www.oracle.com/contracts/docs/cloud_csa_online_v062223_us_eng.pdf), p. 1), prohibits harmful or illegal use and spam. It also prohibits "benchmarking or availability testing of the Services, except as permitted in the Service Specifications", "performance or vulnerability testing of the Services without Oracle's prior written approval", and "cyber currency or crypto currency mining". It says nothing about generating load to stay above a utilization threshold.
  - The Service Descriptions add: "Oracle in its sole discretion may terminate a customer's usage of an Always Free Cloud Service if Oracle identifies unusual activity that violates section 9.3 of the Oracle Cloud Services Agreement" (p. 30). CSA §9.3 covers threats to the Services, illegal acts, Acceptable Use Policy violations and false account or payment details.
- **Reading.** A plain CPU busy-loop matches none of these prohibitions. A load tool that runs network speed tests (the approach described in the [secondary write-up](https://www.51sec.org/2023/05/16/oracle-cloud-cleaning-up-idle-compute-instances-how-to-keep-it/)) is closer to "benchmarking or [...] performance testing of the Services". That is an inference, not an Oracle ruling.
- **Why it is weak.**
  - "May be reclaimed" is a discretionary power. Being above the thresholds is not documented as a guarantee.
  - The thresholds went from 10% to 20% in 2023 (point 2).
  - Oracle does not publish which metric it uses, the sampling interval, or what network utilization is a percentage of.
  - On an E2.1.Micro ("1/8th of an OCPU with the ability to use additional CPU resources"), it is unknown whether 20% CPU is measured against the 1/8 OCPU baseline or the burst capacity.
  - If a 95th-percentile CPU of at least 20% is enough to count as not idle, the CPU would have to be busy for more than 5% of the samples in every 7-day window, about 8.4 hours a week. That figure is inferred, not documented.

### C. Accept a stop and start the VM again

Per the 2022 docs, a reclaimed instance appears as stopped and can be started again, with its boot volume intact (point 3). This costs nothing, but:

- it only works if the stop is noticed;
- the start can be refused while the E2.1.Micro pool is out of capacity (point 3);
- it does not help if Oracle terminates instead of stopping.

### Other documented options (protect the Archive records, not the VM)

- **Copies inside the tenancy.** Always Free includes five volume backups (alongside 200 GB of block storage) and 20 GB of Object Storage ([Always Free Resources](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm)). A copy of the Archive record store there would survive the loss of the instance, but not the loss of the account (point 5).
- **Oracle-side alerting.** Monitoring (500 million ingestion data points) and Notifications (1,000 email notifications a month) are Always Free ([Always Free Resources](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm)). They could report a stopped instance without changing the archiver. Whether that conflicts with #16 is a project decision, not part of this research.

## 5. Other Oracle rules that could stop or delete the VM

1. **Unused accounts.**
   - The FAQ says: "Accounts left idle for 30 days or more may be deemed abandoned and become eligible for suspension or termination" ([FAQ](https://www.oracle.com/cloud/free/faq/)).
   - The docs say: "Free accounts remain active and available to you as long as the account has been used within the past 60 days" ([What Happens When the Promotion Expires](https://docs.oracle.com/en-us/iaas/Content/GSG/Tasks/signingup_topic-What_Happens_When_the_Promotion_Expires.htm)).
   - The FAQ also says Always Free services last "for unlimited time as long as you use the services".
   - None of these sources defines "idle" or "used" for an account. A running VM might count, or a Console sign-in might be needed. Losing the account loses every resource in it, including any backups made under point 4.
2. **The 7-day notice clause for free-only customers.** Oracle may end the use of an Always Free service, or the whole account, upon 7 days' notice if the customer "ha[s] not used the Always Free Cloud Services or ha[s] no activity during the 7 day period preceding the date of the Notice" ([Service Descriptions](https://www.oracle.com/contracts/docs/paas_iaas_universal_credits_3940775.pdf), p. 29). This clause applies only to customers who "only order Always Free Cloud Services". Today that includes this account.
3. **Oracle can change Always Free at any time** ([Service Descriptions](https://www.oracle.com/contracts/docs/paas_iaas_universal_credits_3940775.pdf), p. 30).
   - Secondary report: Oracle halved the Always Free A1 allowance on 2026-06-15 with no announcement. Free-only accounts over the new limit had their instances shut down ([InfoQ](https://www.infoq.com/news/2026/07/oracle-cloud-free-tier-limits/)).
   - The E2.1.Micro allowance currently reads "up to two Always Free VM instances using the VM.Standard.E2.1.Micro shape" ([Always Free Resources](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier_topic-Always_Free_Resources.htm)).
4. **Free Trial expiry.** This no longer applies: the trial is over (point 1).
   - At expiry, "Resources identified as Always Free will not be reclaimed". Paid resources are reclaimed after a 30-day grace period and "can't be recovered" ([FAQ](https://www.oracle.com/cloud/free/faq/); [Free Tier](https://docs.oracle.com/en-us/iaas/Content/FreeTier/freetier.htm)).
   - Some special trial offers do not continue as Always Free. Those accounts are suspended at expiry and deleted 30 days later ([FAQ](https://www.oracle.com/cloud/free/faq/)).
5. **Account conduct.**
   - Free accounts: one per person, and "All contact and billing information provided must be accurate, valid, and used with consent for the duration of the account". Failing this, or failing the CSA, "may result in the suspension or termination of your account" ([FAQ](https://www.oracle.com/cloud/free/faq/)).
   - Any account can be suspended under CSA §9.3 ([CSA](https://www.oracle.com/contracts/docs/cloud_csa_online_v062223_us_eng.pdf), p. 4).
6. **No SLA and no support.** For Always Free, the Cloud Service Continuity Policy, the Cloud Service Level Agreement and the Oracle Cloud Support Policy do not apply ([Service Descriptions](https://www.oracle.com/contracts/docs/paas_iaas_universal_credits_3940775.pdf), p. 29). A Free Tier account cannot open a support ticket about a reclaimed VM ([FAQ](https://www.oracle.com/cloud/free/faq/)).

## Unconfirmed

1. **Whether PAYG is exempt today.** The current docs do not say. The evidence is the 2022 docs, the contract's "only order Always Free" wording, and a 2023 email known only from a third-party copy.
2. **Whether reclamation today stops or terminates.** The current docs say neither. The 2022 docs said "stopping or terminating" and described only the stopped case.
3. **What Oracle's reclamation does with the boot volume** if it terminates the instance.
4. **Whether a warning is sent today, and how far ahead.** The 2022 docs said "without notice". The 2023 email gave one week. The contract's 7 days' notice covers the free-only clause, which may or may not be the same mechanism. The recipient is presumably the account's email address on record; the tenancy administrator address for announcements is documented separately.
5. **How Oracle measures idleness:** which metrics, at what sampling interval, and relative to what. For the E2.1.Micro this means whether 20% CPU is of the 1/8 OCPU baseline or the burst, and what "network utilization" is a percentage of.
6. **Whether artificial load is treated as activity or as "unusual activity".** No Oracle statement either way.
7. **What counts as "use" or "activity" for the 30-day, 60-day and 7-day account rules,** in particular whether a running VM is enough without Console sign-ins.
8. **The account type was read through the API, not checked in the Console.** The Free Trial was assumed to have ended at 30 days, because no trial extension is visible through this call.

## Findings that change the ticket's picture

1. **The account is Free Tier only,** which is exactly the case every Oracle statement on idle reclamation targets.
2. **The bigger risk may be the account, not the instance.** For free-only customers, the contract lets Oracle end the Always Free service or the whole account on 7 days' notice when there is no use or activity. The FAQ adds a 30-day "abandoned account" rule. Both would take every copy of the Archive record store kept in the tenancy with them. Upgrading to Pay As You Go takes the account out of the free-only clause.
3. **Oracle has described reclamation both ways, as a stop and as a termination.** Only the stop is documented as recoverable. A stop alone would not lose the Archive records, but with no heartbeat nobody would notice it.
4. **Pay As You Go is the only option that an Oracle source offers as the remedy.** It costs nothing within Always Free limits, apart from a temporary $100 authorization. Artificial load costs nothing in cash, but no Oracle source backs it, and its target has moved before.
