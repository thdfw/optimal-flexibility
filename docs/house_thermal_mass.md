# Thermal storage with hydronic heating

At a given point in time, the cost of producing heat with an air-to-water heat pump depends on both the price of electricity and the outside weather conditions. Since both of these vary through time, storing heat can be beneficial to shift heat production to times when the thermal price (electricity price / COP) is lowest. We are exploring relatively inexpensive and low-tech ways to store thermal energy in a house with a heat pump system: the house's thermal mass, water tanks, and a combination of both.

In general, since the COP of a heat pump drops as the LWT increases, it is best to be using the coolest water temperature possible. When considering a constant thermal price, the optimal behavior is therefore to be constantly producing heat at the RSWT (the SWT that keeps all zones at setpoint when the most active one is in constant heat call).

<!-- When storing heat for later use, whether we need to produce water warmer than RSWT depends on the storage medium. To accumulate heat in the house's thermal mass, water warmer than RSWT is necessary, as the heating system must supply heat at a higher rate than the rate required to keep the inside temperature stable. When using a stratified water tank, however, this depends on the storage volume. If the tank can contain enough water at RSWT to handle the longest planned discharge, water does not need to be produced any warmer (assuming negligible tank losses). Otherwise, the tank must either be heated warmer than the RSWT, or it must be used in combination with the house's thermal mass.  -->

## The purpose of this document

There is no general answer to whether the heat is best stored in the house or in the tank, as it depends on the combination of many parameters (distribution system characteristics, outside temperature, COP curve, electricity prices, etc.). Figuring out the least expensive way to store heat is the FLO's job. What it is currently missing to do this job well is a physical model of the house as a thermal storage, to replace its current penalties. This is the purpose of this document.

### Why the current penalties are not good

- The **stability penalty** prevents the FLO from reacting to real-time prices. Variations in the house's energy use must be handled without it: since forecast errors are negatively correlated from one hour to the next, the next forecast can be improved by adding the previous hour's error times a tuned constant. This remains a question because an increased load isn't necessarily noise, it can also be a setpoint increase or a window opened by the building occupants. We could for example decide to remove the previous hour's error when we notice a setpoint change, but there is nothing we can do for a true load increase like an opened window. Also, the negative correlation from one hour to the next is not systematic, sometimes it is low for two hours, then high for two hours for example.
- The **RSWT penalty** grows with the horizon, so the FLO regularly chooses to underheat. This is only not a disaster because of the stability penalty.

A uniform price below RSWT would be better, but still misses two things:
- The cost should increase as the house's thermal mass drains (comfort).
- The heat not delivered below RSWT is not saved: the zones cool, and the heat must be given back later, at a higher SWT. This deficit is a debt. If it is not repaid, it is "free energy" that the FLO will take, chronically underheating the house.

The FLO therefore needs a model of the house's thermal mass.

## Storing heat in the house

By allowing the inside temperature to fluctuate around the setpoint, the house can be used as a thermal storage. The amount of energy that can be stored in this way is of course limited by how far above and below setpoint the zones are allowed to deviate in our service agreement with the residents.

### Operating the thermostats

For now, we assume the zones can only be under-heated, which happens when the supply water is below RSWT. We do not force heat calls on or off for now. This keeps the scope to what we need first: a solid replacement for the FLO's current RSWT penalty. This means that, for now, the FLO will not act on the house on thermostats, but only through the SWT, which it controls through the tank state. The zones we act on are therefore always in constant heat call, either under-heated (SWT < RSWT) or heated back up (SWT > RSWT), which we have good data on.

### Energy balance

In each hour, the heat released by the house's thermal mass is the difference between the heat lost to the outside ($Q_{load}$) and the heat supplied by the distribution system ($Q_{dist}$):

$$
\Delta Q_{house}(t) = Q_{load}(t) - Q_{dist}(t)
$$

During an hour in constant heat call ("chc"), the heat supplied by the distribution system is given by:

$$
Q_{dist, chc}(SWT) = m_{chc} \cdot c_p \cdot \Delta T_{chc}(SWT)
$$

Where $m_{chc}$ is the mass of water circulated through the distribution system during an hour in constant heat call (in kg/h), $c_p$ is the heat capacity of water (in kWh/kg/K), and $\Delta T_{chc}$ is the temperature drop in constant heat call (in K), as a function of the SWT.

Using field data from hours in constant heat call (max zone heat call fraction above 0.9), we can build a linear regression $\Delta T_{chc}(SWT) = \beta_0 + \beta_1 \cdot SWT$ that accurately models the temperature drop as a function of the SWT (see the figure below for an example).

![Constant heat call regression](images/chc_regression.png)

It is worth noting that this model neglects two consequences of the house getting warmer/colder as we use it as a thermal storage: the load will increase/decrease as the house will leak more/less to the outside; and the emitters will give off less/more heat in a warmer/colder zone for the same SWT. Since we only under-heat the house, both effects mean the real house discharges a bit more slowly than this model predicts, which is the conservative choice.

### Discharging

With the zones at setpoint and $SWT \geq RSWT$, the thermostats keep the zones at setpoint: the house neither stores nor releases heat.

When $SWT < RSWT$, the zones that need it go into constant heat call but receive less heat than they lose, so the house discharges by $Q_{load} - Q_{dist,chc}(SWT)$ in that hour.

The parameters $m_{chc}$ and $\Delta T_{chc}$ are fitted on periods where the house was naturally in constant heat call, i.e. operating around RSWT: the most demanding zones were calling constantly, while zones with a lower RSWT were satisfied or cycling. The model therefore already reflects the real mix of calling zones near RSWT, which is where the FLO will mostly operate. Further below RSWT, more zones start calling constantly, so more water flows through more emitters than $m_{chc}$ assumes. The house then receives more heat than the model predicts, so the model overestimates how fast the house discharges, which is the conservative choice.

### Recharging

Since we only under-heat the house, charging it means bringing the zones back to setpoint after a discharge. The thermostats do this by themselves as soon as $SWT > RSWT$: the zones below setpoint stay in constant heat call and receive $Q_{dist,chc}(SWT) - Q_{load}$ more heat than they lose, until they are back at setpoint.

The higher the SWT, the faster the house recovers, but the lower the COP. This is where the cost of a discharge is paid: the heat that was not delivered below RSWT is not saved. It is delivered later, at a higher SWT.

### House deficit

To carry this through time, we track the house deficit $D(t) \geq 0$ throughout the FLO's graph: the heat (in kWh) the house has released below setpoint and has not been given back yet. In each hour, the house releases:

$$
\Delta Q_{house}(t, SWT) = Q_{load}(t) - Q_{chc}(SWT), \qquad Q_{chc}(SWT) = \rho \cdot Q_{dist,chc}(SWT)
$$

The FLO works in heat pump thermal kWh throughout, like $Q_{load}$: distribution kWh times $\rho$, the ratio of the heat measured by the heat pump sensors to the heat measured by the distribution sensors. $\rho$ covers both the losses between them and the differences between their sensors, and can reach 1.6. $Q_{dist,chc}$, $D^{max}$ and the $k_i$ are measured by the distribution sensors, so the FLO converts them once, when it reads its request: it multiplies $m_{chc}$, $D^{max}$, $D(0)$ and the levels' step by $\rho$. $\rho$ then appears nowhere else in the FLO, and the deficit is in heat pump thermal kWh too. Leaving $\rho$ out would make the deficit grow by $(\rho - 1) \cdot Q_{dist,chc}$ every hour at RSWT.

The SWT of an hour is the heat pump's expected leaving water temperature when it runs, and the kWh-weighted temperature of the water drawn from the top of the tank when it discharges.

The deficit becomes:

$$
D(t+1) = \min\Big(D^{max},\ \max\big(0,\ D(t) + \Delta Q_{house}(t, SWT(t))\big)\Big)
$$

The deficit grows when the distribution system can't keep up with the load, and shrinks when it can deliver more. The $\max(0, \cdot)$ covers the case where the house is at setpoint and the SWT is warm enough: the thermostats then stop calling constantly, the house receives exactly $Q_{load}$, and the deficit stays at zero.

In the FLO's energy balance, the house therefore takes $\min\big(Q_{chc}(SWT),\ Q_{load} + D\big)$ instead of $Q_{load}$.

The $\min(D^{max}, \cdot)$ keeps the deficit within the comfort band (see [Temperature change by zone](#temperature-change-by-zone)), but it must not be free. Physically, the house keeps cooling past $D^{max}$; capping the deficit without a cost would let the FLO run with cold water indefinitely once at $D^{max}$, which is the "free energy" problem the deficit is meant to remove. The heat clipped by the cap, $\max\big(0,\ D(t) + \Delta Q_{house}(t, SWT(t)) - D^{max}\big)$, is therefore charged as unmet load, at a cost high enough that the FLO only does this when no action can avoid it (e.g. the heat pump can't keep up). We cap and charge rather than forbid these transitions, so that the FLO still has a path when every action exceeds $D^{max}$.

The deficit left at the end of the horizon is charged too, at the price the tank's terminal cost gives heat. Otherwise the FLO would push its debt past the horizon.

Three remarks:
- The deficit is tracked in energy, not in temperature. The house has recovered when the heat has been given back, not when the air is back at setpoint: the air recovers faster than the walls and floors (see below).
- This equation does not use RSWT: the deficit stops growing at the SWT where $Q_{chc}(SWT) = Q_{load}$, which is the RSWT implied by the constant heat call regression (and how the scada computes RSWT). The FLO uses RSWT elsewhere too, so it must use this same value. Otherwise the deficit will grow or shrink while the rest of the FLO thinks the house is exactly at RSWT.
- $Q_{dist,chc}$ assumes the zones are in constant heat call. Inside a single hour, the zones can get back to setpoint before the hour is over and stop calling constantly; the $\max(0, \cdot)$ caps the deficit at zero in that case, which is enough at hourly resolution.

Adding $D$ as a state makes the FLO's graph 3–4x (assuming we need only 3-4 discrete states for the house's thermal mass) bigger, which we are ready to accept.

### Temperature change by zone

When the house loses heat, the zones cool unevenly, since they don't all have the same RSWT and thermal mass. To get an estimate of the temperature drop below setpoint each zone $i$ gets from a given house deficit, we need to fit parameters $k_i$ on past data:

$$
\Delta T_i = k_i \cdot D
$$

The maximum amount of heat that can be stored in the house is the amount it can release before any zone $i$ reaches the coldest temperature it is allowed to be in, $\Delta T_i^{max}$ degrees below setpoint:

$$
D^{max} = \min_i \frac{\Delta T_i^{max}}{k_i}
$$

Below $D^{max}$, a comfort cost charges, each hour, the deficit $D'$ reached at the end of the hour:

$$
C_{comfort} = p^{max} \cdot \Big(v \cdot D' + w \cdot \frac{D'^2}{D^{max}}\Big)
$$

where $p^{max}$ is the max price of heat over the horizon (as for unmet load). It has two terms:
- The linear term, the holding cost, keeps the house's thermal mass a buffer rather than storage the FLO plans on. The FLO cannot tell a plan from an emergency, since it applies the same costs on every run; what differs is the alternative. When it plans ahead, it can store the heat in the tank at a cheap hour instead; when the load turned out higher than forecast in the middle of an expensive period, its only alternative is the heat pump at peak prices. Borrowing a kWh from the house for $h$ hours costs $h \cdot v \cdot p^{max}$, more than storing it in the tank ahead but less than making it at peak, so the FLO fills the tank first and borrows from the house only when the tank cannot cover the load. Without this term, the first kWh of deficit would be almost free, and the FLO would always plan to borrow a little. The one case it does not separate is a tank that is full and a peak longer than it can cover: the plan then counts on the house, as in an emergency, but this does not keep it from charging the tank.
- The quadratic term keeps a margin against model errors, so that the FLO does not sit at $D^{max}$: holding one more kWh at $D^{max}$ for an hour costs $2w \cdot p^{max}$ more.

We start with $v = 0.1$ and $w = 0.1$.

The $k_i$ are not the same in both directions. The house has fast thermal mass (air, furniture, surfaces) and slow thermal mass (walls, floors, structure):
- When the house discharges, the air cools first and the slow mass follows over hours, so the temperature drop per kWh released also depends on how long the discharge lasts.
- When the house recharges, the emitters warm the air first. The air reaches setpoint before the slow mass has recovered, so the air temperature rises faster per kWh than it fell.

We therefore fit $k_i$ only on discharge episodes, ideally of the duration the FLO typically plans (a few hours). This is all we need: the $k_i$ are only used for the discharge side (the capacity $D^{max}$ and the comfort cost of a given deficit), while the deficit itself is tracked in energy.

### Initial deficit

The FLO receives the deficit at the start of each run as a parameter, $D(0)$. It cannot be read from the zone temperatures alone: right after a recovery, the air is back at setpoint but the slow mass is still owed heat, so the debt would be erased.

Instead, the caller carries $D$ over from one hour to the next, using the heat actually delivered. The caller works in distribution kWh, which its sensors measure; the FLO multiplies $D(0)$ by $\rho$ (see [House deficit](#house-deficit)):

$$
D_{carried} = \min\Big(D^{max},\ \max\big(0,\ D_{prev} + Q_{load}^{est} / \rho - Q_{dist}^{measured}\big)\Big)
$$

The zone temperatures can only raise this estimate, catching a house colder than the model thinks:

$$
D(0) = \max\Big(D_{carried},\ \max_i \frac{\max\big(0,\ T_i^{setpoint} - T_i\big)}{k_i}\Big)
$$

Errors in $Q_{load}^{est}$ can make $D$ drift. To prevent this, $D$ is reset to 0 when every zone has been in heat call less than 80% of the last 15 minutes: the thermostats are then satisfied, so the house is not owed heat. A zone that is owed heat is below setpoint and calls constantly.

## Storing heat in the water tank

Raising the temperature of the water inside the tank allows it to store more heat with the same amount of water. For a tank containing a mass $m_{tank}$ of water, and neglecting losses, the useful heat depends on the average water temperature difference between the start and end of the discharge:

$$
\Delta Q_{tank} = m_{tank} \cdot c_p \cdot \Delta \bar{T}_{tank}
$$

To get the most heat out of a given tank (and therefore maximize the potential discharge duration), we must maximize the temperature drop it sees. This temperature drop depends heavily on the discharge method (continuous hot water to the house at low flow, bursts of hot water to the house, or injection mixing). 

Importantly, the useful heat grows faster than the tank's temperature: hotter water can be circulated on average more slowly in the house (either at constant low flow or in bursts), which results in colder return water temperatures.

The tank alone keeps the house at setpoint until the water leaving the top of the tank falls below RSWT. Past that point, the tank can still give heat to the house, but less than the house loses: the house discharges alongside the tank (see the previous section). Stirring the tank makes the top temperature drop below RSWT sooner than when it is fully stratified, so the house starts discharging sooner.

>Result: To store heat in hot water using the lowest possible temperatures, we must determine the discharge method that maximizes the temperature drop seen by the tank. This means preserving stratification as much as possible, as well as minimizing the temperature of the water coming back to the tank.

Depending on the characteristics of the building (e.g., emitter sizing and pump speeds), maximizing the temperature drop seen by the tank means finding the best of the following alternatives:
- Infrequent bursts of hot water sent directly to the house (the current method): the water cools while it sits in the emitters between calls. This works best with emitters that hold a lot of water and short calls.
- A slowed-down distribution pump: a constant, low flow of hot water. The most dependable way to get a cold return, as long as every radiator or zone still gets enough heat. We can find that mass flow rate based on MCPDT.
- Injection mixing: blends return water into the supply to lower its temperature. Set to RSWT with full flow through the house, it usually gives the warmest return of the three. Set as a cap above RSWT, or paired with a slower pump, it can still give a cold return.

The FLO already has what it takes to model different RWT based on the SWT and load. This is more compute during the building of the transition matrix but doesn't change the size of the graph being built in real time. The main disadvantage is more that it isn't that accurate (it is hard to predict RWT today). Controlling the discharge with a mixing valve or a slowed-down distribution pump would make the RWT easier to predict.

<!-- ## Other thoughts

- When combining with the house's thermal mass, stored water can be useful anywhere above room temperature. 
- Another important question: do we allow the tanks to go any colder than RSWT? When we a storage than seperate to a buffer tank, it's fine to coold the storage further. But when we only have a buffer tank, then when we start the heat pump again we need to be immediately providnig water at RSWT or above. So the tank can not drop any colder than RSWT-heat pump DeltaT. Actually this depends on the relative flow rate of the primary and dist pumps and what we could get out of the sieg loop.
-First, this is also a question of time. To charge the building by 2degF efficiently, one must be in contant heat call. You can use water just above RSWT, or much higher, the difference is how fast the zones will heat up. Hotter zones leak more and the load increases. The tanks on the other hand are very well insulated, possibly much better insulated than the house, and their losses still contribute to heating the house. -->
