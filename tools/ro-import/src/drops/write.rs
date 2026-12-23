//! Writing the copy: the rows go in and out as arrays (`UNNEST`), one fixed statement per table.

use sqlx::PgConnection;

use super::DropError;
use super::diff::{CopyPlan, Write};
use super::rows::{
    Attributes, CandidateSettings, ChestCandidate, DropGroup, DropTableLink, GroupMember,
    MonsterSlot, Reward,
};

/// The rows replaced by a write, which are deleted first.
fn replaced<R: Clone>(writes: &[Write<R>]) -> Vec<R> {
    writes.iter().filter_map(|w| w.replaces.clone()).collect()
}

fn rows<R: Clone>(writes: &[Write<R>]) -> Vec<R> {
    writes.iter().map(|w| w.row.clone()).collect()
}

/// Writes the plan: first the replaced rows are deleted (leaf tables only: slots, members and
/// candidates), then groups before their members and lots, so every foreign key holds.
pub(crate) async fn write(conn: &mut PgConnection, plan: &CopyPlan) -> Result<(), DropError> {
    delete_slots(conn, &replaced(&plan.slots.writes)).await?;
    delete_members(
        conn,
        Owner::Monster,
        &replaced(&plan.monster_members.writes),
    )
    .await?;
    delete_members(conn, Owner::Chest, &replaced(&plan.chest_members.writes)).await?;
    delete_candidates(conn, &replaced(&plan.candidates.writes)).await?;
    insert_groups(conn, Owner::Monster, &rows(&plan.monster_groups.writes)).await?;
    insert_members(conn, Owner::Monster, &rows(&plan.monster_members.writes)).await?;
    insert_links(conn, &rows(&plan.links.writes)).await?;
    insert_slots(conn, &rows(&plan.slots.writes)).await?;
    insert_groups(conn, Owner::Chest, &rows(&plan.chest_groups.writes)).await?;
    insert_members(conn, Owner::Chest, &rows(&plan.chest_members.writes)).await?;
    insert_candidates(conn, &rows(&plan.candidates.writes)).await?;
    Ok(())
}

/// Which group table and member table a statement writes. Each statement is a literal of its own,
/// checked at compile time (K81), so every table gets its own `query!` arm.
#[derive(Clone, Copy)]
enum Owner {
    /// `monster_drop_group`, `monster_drop_group_item`.
    Monster,
    /// `exchange_reward_group`, `exchange_reward_group_item`.
    Chest,
}

/// One column of `rows`, as the array a statement binds.
fn column<R, T>(rows: &[R], value: impl Fn(&R) -> T) -> Vec<T> {
    rows.iter().map(value).collect()
}

// Nullable array parameters are bound with `as _`: the checked type of an `integer[]` parameter is
// `&[i32]`, which cannot carry the NULL elements of a `&[Option<i32>]`.

async fn insert_groups(
    conn: &mut PgConnection,
    owner: Owner,
    groups: &[DropGroup],
) -> Result<(), DropError> {
    if groups.is_empty() {
        return Ok(());
    }
    let ids = column(groups, |g| g.drop_group_id);
    let descriptions = column(groups, |g| g.description.clone());
    match owner {
        Owner::Monster => {
            sqlx::query!(
                "INSERT INTO content.monster_drop_group (drop_group_id, description) \
                 SELECT * FROM UNNEST($1::integer[], $2::text[])",
                &ids[..],
                &descriptions[..] as _
            )
            .execute(&mut *conn)
            .await?
        }
        Owner::Chest => {
            sqlx::query!(
                "INSERT INTO content.exchange_reward_group (drop_group_id, description) \
                 SELECT * FROM UNNEST($1::integer[], $2::text[])",
                &ids[..],
                &descriptions[..] as _
            )
            .execute(&mut *conn)
            .await?
        }
    };
    Ok(())
}

async fn insert_members(
    conn: &mut PgConnection,
    owner: Owner,
    members: &[GroupMember],
) -> Result<(), DropError> {
    if members.is_empty() {
        return Ok(());
    }
    let groups = column(members, |m| m.drop_group_id);
    let numbers = column(members, |m| m.member_number);
    let items = column(members, |m| m.item_id);
    let amounts = column(members, |m| m.attributes.amount);
    let durations = column(members, |m| m.attributes.duration);
    let expirations = column(members, |m| m.attributes.expiration_time);
    let weights = column(members, |m| m.weight);
    match owner {
        Owner::Monster => {
            sqlx::query!(
                "INSERT INTO content.monster_drop_group_item \
                 (drop_group_id, member_number, item_id, amount, duration, expiration_time, weight) \
                 SELECT * FROM UNNEST($1::integer[], $2::smallint[], $3::integer[], $4::integer[], \
                     $5::integer[], $6::integer[], $7::integer[])",
                &groups[..],
                &numbers[..],
                &items[..],
                &amounts[..],
                &durations[..],
                &expirations[..],
                &weights[..]
            )
            .execute(&mut *conn)
            .await?
        }
        Owner::Chest => {
            sqlx::query!(
                "INSERT INTO content.exchange_reward_group_item \
                 (drop_group_id, member_number, item_id, amount, duration, expiration_time, weight) \
                 SELECT * FROM UNNEST($1::integer[], $2::smallint[], $3::integer[], $4::integer[], \
                     $5::integer[], $6::integer[], $7::integer[])",
                &groups[..],
                &numbers[..],
                &items[..],
                &amounts[..],
                &durations[..],
                &expirations[..],
                &weights[..]
            )
            .execute(&mut *conn)
            .await?
        }
    };
    Ok(())
}

async fn delete_members(
    conn: &mut PgConnection,
    owner: Owner,
    members: &[GroupMember],
) -> Result<(), DropError> {
    if members.is_empty() {
        return Ok(());
    }
    let groups = column(members, |m| m.drop_group_id);
    let numbers = column(members, |m| m.member_number);
    match owner {
        Owner::Monster => {
            sqlx::query!(
                "DELETE FROM content.monster_drop_group_item t \
                 USING UNNEST($1::integer[], $2::smallint[]) AS k(drop_group_id, member_number) \
                 WHERE t.drop_group_id = k.drop_group_id AND t.member_number = k.member_number",
                &groups[..],
                &numbers[..]
            )
            .execute(&mut *conn)
            .await?
        }
        Owner::Chest => {
            sqlx::query!(
                "DELETE FROM content.exchange_reward_group_item t \
                 USING UNNEST($1::integer[], $2::smallint[]) AS k(drop_group_id, member_number) \
                 WHERE t.drop_group_id = k.drop_group_id AND t.member_number = k.member_number",
                &groups[..],
                &numbers[..]
            )
            .execute(&mut *conn)
            .await?
        }
    };
    Ok(())
}

async fn insert_links(conn: &mut PgConnection, links: &[DropTableLink]) -> Result<(), DropError> {
    if links.is_empty() {
        return Ok(());
    }
    let npcs = column(links, |l| l.npc_id);
    let tables = column(links, |l| l.drop_table_id);
    sqlx::query!(
        "INSERT INTO content.monster_drop_table (npc_id, drop_table_id) \
         SELECT * FROM UNNEST($1::integer[], $2::integer[])",
        &npcs[..],
        &tables[..]
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn insert_slots(conn: &mut PgConnection, slots: &[MonsterSlot]) -> Result<(), DropError> {
    if slots.is_empty() {
        return Ok(());
    }
    let tables = column(slots, |s| s.drop_table_id);
    let numbers = column(slots, |s| s.slot_number);
    let items = column(slots, |s| s.target.item_id());
    let groups = column(slots, |s| s.target.drop_group_id());
    let rates = column(slots, |s| s.drop_rate);
    let runes = column(slots, |s| s.rune_type);
    let days = column(slots, |s| s.verified_on.clone());
    sqlx::query!(
        "INSERT INTO content.monster_drop_slot \
         (drop_table_id, slot_number, item_id, drop_group_id, drop_rate, rune_type, verified_on) \
         SELECT k.drop_table_id, k.slot_number, k.item_id, k.drop_group_id, k.drop_rate, k.rune_type, \
             k.verified_on::date \
         FROM UNNEST($1::integer[], $2::smallint[], $3::integer[], $4::integer[], $5::integer[], \
             $6::integer[], $7::text[]) \
             AS k(drop_table_id, slot_number, item_id, drop_group_id, drop_rate, rune_type, verified_on)",
        &tables[..],
        &numbers[..],
        &items[..] as _,
        &groups[..] as _,
        &rates[..] as _,
        &runes[..],
        &days[..] as _
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn delete_slots(conn: &mut PgConnection, slots: &[MonsterSlot]) -> Result<(), DropError> {
    if slots.is_empty() {
        return Ok(());
    }
    let tables = column(slots, |s| s.drop_table_id);
    let numbers = column(slots, |s| s.slot_number);
    sqlx::query!(
        "DELETE FROM content.monster_drop_slot t \
         USING UNNEST($1::integer[], $2::smallint[]) AS k(drop_table_id, slot_number) \
         WHERE t.drop_table_id = k.drop_table_id AND t.slot_number = k.slot_number",
        &tables[..],
        &numbers[..]
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

/// The attribute columns of a candidate: set for an item, NULL for a group.
fn candidate_attributes(c: &ChestCandidate) -> Option<Attributes> {
    match c.reward {
        Reward::Item { attributes, .. } => Some(attributes),
        Reward::Group(_) => None,
    }
}

async fn insert_candidates(
    conn: &mut PgConnection,
    candidates: &[ChestCandidate],
) -> Result<(), DropError> {
    if candidates.is_empty() {
        return Ok(());
    }
    let settings = |f: fn(&CandidateSettings) -> i32| column(candidates, |c| f(&c.settings));
    let attribute =
        |f: fn(Attributes) -> i32| column(candidates, |c| candidate_attributes(c).map(f));
    let ids = column(candidates, |c| c.exchange_reward_id);
    let required = column(candidates, |c| c.required_item_id);
    let slots = column(candidates, |c| c.slot_number);
    let descriptions = column(candidates, |c| c.settings.group_description.clone());
    let zones = settings(|s| s.zone_id);
    let nations = settings(|s| s.nation);
    let minimums = column(candidates, |c| c.settings.level_minimum);
    let maximums = column(candidates, |c| c.settings.level_maximum);
    let items = column(candidates, |c| c.reward.target().item_id());
    let groups = column(candidates, |c| c.reward.target().drop_group_id());
    let durations = attribute(|a| a.duration);
    let counts = attribute(|a| a.amount);
    let runes = settings(|s| s.rune_type);
    let flags = column(candidates, |c| c.settings.item_flag);
    let expirations = attribute(|a| a.expiration_time);
    let weights = column(candidates, |c| c.settings.weight);
    let chances = column(candidates, |c| c.settings.chance_basis_points);
    let active = column(candidates, |c| c.settings.is_active);
    let days = column(candidates, |c| c.settings.verified_on.clone());
    sqlx::query!(
        "INSERT INTO content.exchange_reward \
         (exchange_reward_id, required_item_id, slot_number, group_description, zone_id, nation, \
          level_minimum, level_maximum, item_id, drop_group_id, item_duration, item_count, rune_type, \
          item_flag, item_expiration, weight, chance_basis_points, is_active, verified_on) \
         SELECT k.exchange_reward_id, k.required_item_id, k.slot_number, k.group_description, k.zone_id, \
             k.nation, k.level_minimum, k.level_maximum, k.item_id, k.drop_group_id, k.item_duration, \
             k.item_count, k.rune_type, k.item_flag, k.item_expiration, k.weight, k.chance_basis_points, \
             k.is_active, k.verified_on::date \
         FROM UNNEST($1::integer[], $2::integer[], $3::smallint[], $4::text[], $5::integer[], \
             $6::integer[], $7::smallint[], $8::smallint[], $9::integer[], $10::integer[], $11::integer[], \
             $12::integer[], $13::integer[], $14::smallint[], $15::integer[], $16::integer[], $17::integer[], \
             $18::boolean[], $19::text[]) \
             AS k(exchange_reward_id, required_item_id, slot_number, group_description, zone_id, nation, \
                  level_minimum, level_maximum, item_id, drop_group_id, item_duration, item_count, rune_type, \
                  item_flag, item_expiration, weight, chance_basis_points, is_active, verified_on)",
        &ids[..],
        &required[..],
        &slots[..],
        &descriptions[..],
        &zones[..],
        &nations[..],
        &minimums[..],
        &maximums[..],
        &items[..] as _,
        &groups[..] as _,
        &durations[..] as _,
        &counts[..] as _,
        &runes[..],
        &flags[..],
        &expirations[..] as _,
        &weights[..] as _,
        &chances[..] as _,
        &active[..],
        &days[..] as _
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

async fn delete_candidates(
    conn: &mut PgConnection,
    candidates: &[ChestCandidate],
) -> Result<(), DropError> {
    if candidates.is_empty() {
        return Ok(());
    }
    let ids = column(candidates, |c| c.exchange_reward_id);
    sqlx::query!(
        "DELETE FROM content.exchange_reward WHERE exchange_reward_id = ANY($1)",
        &ids[..]
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}
