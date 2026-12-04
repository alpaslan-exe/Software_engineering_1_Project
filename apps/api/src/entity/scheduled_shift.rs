 
/**Author: Jimmie Turner

**/
use chrono::{DateTime, Utc};
use sqlx::{FromRow, Postgres, Transaction};

struct ScheduledShift {
    start_time:  DateTime<Utc>;
    end_time: DateTime<Utc>;
    state: string;
}
impl ScheduleShift{
 
    //finds time conflicts between schedules
    fn find_overlap(tx: &mut Transaction<'_,Postgres>, worker_id: i64,start_time:DateTime<Utc>, end_time:DateTime<Utc, 
    exclude_ids: &i64)->Option<ScheduledShift> {
  
        //stub
        OK(0)
 }

 // Total amount of minutes a worker is scheduled for
    fn scheduled_minutes_in_weeks(tx: &mut Transaction<, worker_id: i64, week_start:DateTime<Utc>, 
        exclude_ids: &i64)->i64 {

        //stub, to be implemented
                OK(0)
    }
}